//! The parts of a file.
//!
//! A head with the page is followed by data sets. Each has a number and holds a text, or frames, a painted picture, or what a
//! spreadsheet or a database has; the first is that of the document itself. After them come lists for the whole document, and in
//! most files a table at the end that says where those are. Nothing here fails on damage: what is not there is left out.

use docmeleon_core::{Budget, Error, Limits};

use crate::bytes::{Items, long, signed, sized, word};
use crate::group::{self, Cell, Frame, Painting};
use crate::looks::{Font, Ruler, Styles, pascal};
use crate::text::{Text, columns};

/// What a data set starts with.
pub(crate) const SET: &[u8] = b"DSET";
/// What the files start with, after their version.
const SIGNATURE: &[u8] = b"BOBO";
/// The end of a file: before this comes where the table of its parts is.
const END: [u8; 12] = [0xff, 0xfe, 0xfd, 0xfc, 0xfb, 0xfa, 0xf9, 0xf8, 0xf0, 0xf1, 0xf2, 0xf3];

/// Which programs a file is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Version {
    /// ClarisWorks 1.
    One,
    /// ClarisWorks 2 and 3.
    Two,
    /// ClarisWorks 4.
    Four,
    /// ClarisWorks 5 and AppleWorks 5.
    Five,
    /// AppleWorks 6.
    Six,
}

impl Version {
    fn of(number: u8) -> Option<Version> {
        Some(match number {
            1 => Version::One,
            2 => Version::Two,
            4 => Version::Four,
            5 => Version::Five,
            6 => Version::Six,
            _ => return None,
        })
    }
}

/// What a document or a data set is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    /// Frames and shapes. Those of a page and of a line of text are one too.
    Drawing,
    /// Text.
    Text,
    /// A spreadsheet.
    Spreadsheet,
    /// A database.
    Database,
    /// A painted picture.
    Painting,
    /// The pages of a presentation.
    Presentation,
    /// A table.
    Table,
    /// Another number.
    Other(u8),
}

impl Kind {
    fn of(number: u8) -> Kind {
        match number {
            0 => Kind::Drawing,
            1 => Kind::Text,
            2 => Kind::Spreadsheet,
            3 => Kind::Database,
            4 => Kind::Painting,
            5 => Kind::Presentation,
            6 => Kind::Table,
            other => Kind::Other(other),
        }
    }
}

/// A file, taken apart as far as its [`Version`]; [`File::parts`] goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: &'a [u8],
    version: Version,
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// The page.
    pub page: PageSetup,
    /// What is known of the document.
    pub summary: Summary<'a>,
    /// Its data sets.
    pub sets: Vec<Set<'a>>,
    /// The rulers of versions 1 and 2, by their numbers.
    pub rulers: Vec<Ruler>,
    /// The fonts of version 2.
    pub fonts: Vec<Font>,
    /// The styles since version 4.
    pub styles: Styles,
    /// How many things were left out, or were not whole.
    pub damaged: usize,
}

/// The page, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PageSetup {
    /// How high the paper is.
    pub height: u16,
    /// How wide.
    pub width: u16,
    /// The margins: at the top, left, at the bottom, right.
    pub margins: [u16; 4],
    /// The number of the first page.
    pub first_page: i16,
    /// The columns of version 2: how many, their widths, and the gaps after them. Later versions have them in
    /// [`Text::sections`].
    pub columns: (u16, [u16; 9], [u16; 9]),
}

/// What the program asks of a document, in the letters of the Macintosh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary<'a> {
    /// The title.
    pub title: &'a [u8],
    /// What kind of document it is.
    pub category: &'a [u8],
    /// What is in it.
    pub description: &'a [u8],
    /// Who wrote it.
    pub author: &'a [u8],
    /// Which version of the document it is.
    pub version: &'a [u8],
    /// Words to find it by.
    pub keywords: &'a [u8],
}

/// A data set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Set<'a> {
    /// Its number, by which others know it.
    pub number: u16,
    /// The number of the one that it is part of, or 0.
    pub parent: u16,
    /// What it is.
    pub kind: Kind,
    /// What is in it.
    pub content: Content<'a>,
}

/// What is in a data set.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Content<'a> {
    /// A text.
    Text(Text<'a>),
    /// Frames.
    Frames(Vec<Frame<'a>>),
    /// A painted picture.
    Painting(Painting<'a>),
    /// The cells of a table.
    Table(Vec<Cell>),
    /// Something that is not read.
    Unread,
}

/// Whether a file is one of ClarisWorks or AppleWorks, of whatever version and kind.
pub fn is_clarisworks(data: &[u8]) -> bool {
    matches!(data.first(), Some(1..=6)) && data.get(4..8) == Some(SIGNATURE)
}

impl<'a> File<'a> {
    /// Finds out of which version a file is.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if !is_clarisworks(data) {
            return Err(Error::NotThisFormat);
        }
        Ok(File { data, version: Version::of(data[0]).ok_or(Error::UnsupportedVersion)? })
    }

    /// The bytes of the file, as they were.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Of which version it is.
    pub fn version(&self) -> Version {
        self.version
    }

    /// What the document is: what its first data set is. `None` if it has none.
    pub fn kind(&self) -> Option<Kind> {
        let head = sized(self.data, self.first_set()? + SET.len())?.0;
        head.get(12).copied().map(Kind::of)
    }

    fn first_set(&self) -> Option<usize> {
        find(self.data, 0, SET)
    }

    /// Takes the file apart.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'a>, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts<'a>, Error> {
        budget.work(self.data.len())?;
        let mut parts = Parts { page: self.page().unwrap_or_default(), ..Parts::default() };
        let after = self.sets(&mut parts, budget)?;
        let table = self.table();
        // The parts have their name before them. Without a table they are the next with that name.
        let part = |name: &[u8]| {
            let is_there = |&at: &usize| self.data.get(at..).is_some_and(|data| data.starts_with(name));
            let known = table.and_then(|table| {
                table
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .find(|entry| entry.starts_with(name))
                    .and_then(|entry| long(entry, 4))
            });
            let at = known.map(|at| at as usize).filter(is_there).or_else(|| find(self.data, after, name))?;
            self.data.get(at + name.len()..)
        };
        budget.work(self.data.len())?;
        if let Some(data) = part(b"DSUM") {
            parts.summary = Summary::of(data).unwrap_or_default();
        }
        match self.version {
            Version::One | Version::Two => {
                // The first version has the numbers only.
                let list = part(b"FNTM").and_then(|data| Items::of(sized(data, 0)?.0));
                parts.fonts = Font::all(&list.unwrap_or_default(), budget)?;
                self.rulers(&mut parts, budget)?;
            }
            _ => match part(b"STYL") {
                Some(data) => parts.styles = Styles::of(data, self.version, budget)?,
                None => parts.damaged += 1,
            },
        }
        Ok(parts)
    }

    /// The page, in the head.
    fn page(&self) -> Option<PageSetup> {
        // Later versions have twelve bytes more before it.
        let at = if self.version >= Version::Five { 30 } else { 18 };
        let [height, width, top, left, bottom, right] = [0, 2, 4, 6, 8, 10].map(|n| word(self.data, at + n));
        let first_page = match self.version {
            Version::One => 0x4c,
            Version::Two => 0x4e,
            Version::Four => 0x54,
            Version::Five | Version::Six => 0x60,
        };
        Some(PageSetup {
            height: height?,
            width: width?,
            margins: [top?, left?, bottom?, right?],
            first_page: signed(self.data, first_page)?,
            columns: match self.version {
                Version::Two => columns(self.data.get(0x132..)?, 2, 20)?,
                _ => Default::default(),
            },
        })
    }

    /// The rulers of the first two versions, in their heads.
    fn rulers(&self, parts: &mut Parts<'a>, budget: &mut Budget) -> Result<(), Error> {
        let at = if self.version == Version::One { 0x114 } else { 0x158 };
        let Some(list) = sized(self.data, at).and_then(|(list, _)| Items::of(list)) else {
            parts.damaged += 1;
            return Ok(());
        };
        for item in list.iter() {
            let ruler = Ruler::of(item, self.version).unwrap_or_default();
            budget.memory(size_of::<Ruler>() + size_of_val(&ruler.tabs[..]))?;
            parts.rulers.push(ruler);
        }
        Ok(())
    }

    /// Takes the data sets, and says where they end.
    fn sets(&self, parts: &mut Parts<'a>, budget: &mut Budget) -> Result<usize, Error> {
        let Some(mut at) = self.first_set() else {
            parts.damaged += 1;
            return Ok(self.data.len());
        };
        loop {
            budget.work(1)?;
            let next = match sized(self.data, at + SET.len()) {
                Some((head, after)) => self.set(head, after, parts, budget)?,
                None => {
                    parts.damaged += 1;
                    at + SET.len()
                }
            };
            if self.data[next..].starts_with(SET) {
                at = next;
                continue;
            }
            // Those of spreadsheets do not end where their lists do.
            match find(self.data, next, SET) {
                Some(found) => at = found,
                None => return Ok(next),
            }
        }
    }

    /// Takes a data set, and says where it ends.
    fn set(
        &self,
        head: &'a [u8],
        after: usize,
        parts: &mut Parts<'a>,
        budget: &mut Budget,
    ) -> Result<usize, Error> {
        let (Some(&kind), Some(number)) = (head.get(12), word(head, 14)) else {
            parts.damaged += 1;
            return Ok(after);
        };
        let kind = Kind::of(kind);
        // A text and a spreadsheet have other things where the others have a list of items.
        let is_list = word(head, 2) == Some(0xffff);
        let (content, next) = if kind == Kind::Text && !is_list {
            let (text, next, is_whole) = Text::of(self.data, head, after, self.version, budget)?;
            parts.damaged += usize::from(!is_whole);
            (Content::Text(text), next)
        } else {
            let (lists, next) = group::lists(self.data, after, budget)?;
            let content = match (kind, Items::of(head)) {
                (Kind::Drawing, Some(items)) if is_list => {
                    Content::Frames(group::frames(&items, &lists, self.version, budget)?)
                }
                (Kind::Painting, Some(items)) if is_list => {
                    Painting::of(items.extra, &lists, budget)?.map_or(Content::Unread, Content::Painting)
                }
                (Kind::Table, _) if is_list => Content::Table(group::cells(&lists, budget)?),
                _ => Content::Unread,
            };
            (content, next)
        };
        budget.memory(size_of::<Set<'_>>())?;
        parts.sets.push(Set { number, parent: word(head, 18).unwrap_or(0), kind, content });
        Ok(next)
    }

    /// The entries of the table of parts: a name and a place each.
    fn table(&self) -> Option<&'a [u8]> {
        // A Macintosh's resources may come after the end.
        let end = self.data.windows(END.len()).rposition(|bytes| bytes == END)?;
        let at = long(self.data, end.checked_sub(4)?)? as usize;
        self.data.get(at..)?.starts_with(b"ETBL").then(|| sized(self.data, at + 4))?.map(|(table, _)| table)
    }
}

impl<'a> Summary<'a> {
    fn of(data: &'a [u8]) -> Option<Summary<'a>> {
        let (data, _) = sized(data, 0)?;
        let mut of = [&[][..]; 6];
        let mut at = 0;
        for text in &mut of {
            let Some((bytes, next)) = sized(data, at) else { break };
            *text = pascal(bytes, 0);
            at = next;
        }
        let [title, category, description, author, version, keywords] = of;
        Some(Summary { title, category, description, author, version, keywords })
    }
}

/// Where these bytes are next.
fn find(data: &[u8], from: usize, bytes: &[u8]) -> Option<usize> {
    let found = data.get(from..)?.windows(bytes.len()).position(|window| window == bytes)?;
    Some(from + found)
}
