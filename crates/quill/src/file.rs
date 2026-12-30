//! The file: a head, the text, and three tables.

use std::borrow::Cow;

use docmeleon_core::Error;

/// How long the head is, and what comes after that number.
const HEAD: usize = 20;
const NAME: &[u8] = b"vrm1qdf0";
/// How long the head of a table is, and one paragraph in the first table.
const TABLE: usize = 8;
const ENTRY: usize = 14;
/// Where the tab stops are in the last table, on the QL and under DOS.
const TABS: [usize; 2] = [20, 22];

/// A file of which only the start has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    /// The higher byte of a number is the first one, as on the QL.
    is_ql: bool,
}

/// Whether the higher byte of numbers comes first, if this is a file of Quill's.
fn order(data: &[u8]) -> Option<bool> {
    let (len, rest) = data.split_at_checked(2)?;
    if !rest.starts_with(NAME) {
        return None;
    }
    match len {
        [0, 20] => Some(true),
        [20, 0] => Some(false),
        _ => None,
    }
}

/// Whether a file is a document of Quill's.
pub fn is_quill(data: &[u8]) -> bool {
    order(data).is_some()
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Quill's.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        let is_ql = order(data).ok_or(Error::NotThisFormat)?;
        Ok(File { data: Cow::Borrowed(data), is_ql })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()), is_ql: self.is_ql }
    }

    /// Whether it is one of the QL, and not of DOS.
    pub fn is_ql(&self) -> bool {
        self.is_ql
    }

    fn word(&self, at: usize) -> Option<usize> {
        let bytes = self.data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.is_ql { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) }.into())
    }

    fn long(&self, at: usize) -> Option<usize> {
        let [first, second] = [self.word(at)?, self.word(at.checked_add(2)?)?];
        Some(if self.is_ql { first << 16 | second } else { second << 16 | first })
    }

    /// Where the table of the paragraphs is: right after the text.
    fn table(&self) -> usize {
        self.long(10).unwrap_or(usize::MAX)
    }

    /// The text, and where it starts. The header and the footer are its first two paragraphs.
    pub(crate) fn text(&self) -> (&[u8], usize) {
        let end = self.table().clamp(HEAD, self.data.len().max(HEAD));
        (self.data.get(HEAD..end).unwrap_or_default(), HEAD)
    }

    /// What the table says of paragraphs, each with where its text starts. `None` where the file ends before it.
    pub(crate) fn paragraphs(&self) -> impl Iterator<Item = Option<(usize, Shape)>> {
        let table = self.table();
        let count = table.checked_add(4).and_then(|at| self.word(at));
        let count_or_one = count.unwrap_or(1);
        // The first is of no paragraph.
        (1..=count_or_one).map(move |number| {
            let at = table.checked_add(TABLE + ENTRY * number)?;
            let shape = self.data.get(at.checked_add(6)?..at + 12)?;
            let shape = Shape {
                left: shape[1],
                indent: shape[2],
                right: shape[3],
                justified: shape[4],
                tabs: shape[5],
            };
            Some((self.long(at)?, shape))
        })
    }

    /// The last table: how pages are, and the tab stops.
    pub(crate) fn layout(&self) -> Option<Layout<'_>> {
        let at = self.table().checked_add(self.word(14)?)?.checked_add(self.word(16)?)?;
        let table = self.data.get(at..)?;
        let len = self.word(18)?;
        let is_whole = len <= table.len();
        let table = &table[..len.min(table.len())];
        let tabs = TABS[usize::from(!self.is_ql)];
        let (head, left) = table.split_at_checked(tabs)?;
        // Behind those that are in use is what was left there.
        let mut left = &left[..left.len().min(self.word(at + tabs - 8)?)];
        // The same things are in another order.
        let places: [usize; 11] = if self.is_ql {
            [6, 0, 2, 3, 4, 14, 15, 16, 17, 18, 19]
        } else {
            [4, 0, 1, 2, 3, 16, 17, 18, 19, 20, 21]
        };
        let [top, bottom, gap, length, first, header, footer, below, above, bold_header, bold_footer] =
            places.map(|place| head[place]);
        let mut tabs = Vec::new();
        while let [number, len, rest @ ..] = left {
            let Some(stops) = usize::from(*len).checked_sub(2).and_then(|len| rest.get(..len)) else { break };
            if *number == 0 {
                break;
            }
            tabs.push((*number, stops));
            left = &rest[stops.len()..];
        }
        let bands = [(header, below, bold_header), (footer, above, bold_footer)];
        let bands = bands.map(|(place, room, bold)| Band { place, room, is_bold: bold != 0 });
        Some(Layout { is_whole, top, bottom, gap, length, first, bands, tabs })
    }
}

/// How a paragraph stands: columns, counted from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Shape {
    pub(crate) left: u8,
    /// Where its first line starts.
    pub(crate) indent: u8,
    pub(crate) right: u8,
    pub(crate) justified: u8,
    /// The number of its tab stops.
    pub(crate) tabs: u8,
}

impl Default for Shape {
    /// What the program starts with.
    fn default() -> Shape {
        Shape { left: 9, indent: 14, right: 69, justified: 2, tabs: 1 }
    }
}

/// How pages are, in lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Layout<'a> {
    /// The file has all of it.
    pub(crate) is_whole: bool,
    pub(crate) top: u8,
    pub(crate) bottom: u8,
    /// Empty lines between two lines.
    pub(crate) gap: u8,
    pub(crate) length: u8,
    /// The number of the first page.
    pub(crate) first: u8,
    /// The header and the footer.
    pub(crate) bands: [Band; 2],
    /// Tab stops by their numbers: two bytes for each, its column and what text does there.
    pub(crate) tabs: Vec<(u8, &'a [u8])>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Band {
    /// 0 if there is none, and else whether it is at the left, in the middle or at the right.
    pub(crate) place: u8,
    /// Empty lines between it and the text.
    pub(crate) room: u8,
    pub(crate) is_bold: bool,
}

impl Default for Layout<'_> {
    /// What the program starts with.
    fn default() -> Self {
        let none = Band::default();
        Layout {
            is_whole: false,
            top: 6,
            bottom: 3,
            gap: 0,
            length: 66,
            first: 1,
            bands: [none; 2],
            tabs: Vec::new(),
        }
    }
}
