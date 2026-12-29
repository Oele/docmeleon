//! What a file is, and what is in it: a head of 256 bytes, the text, and pages that say how it looks.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Length, Limits};
use docmeleon_packing::ole::{self, Ole};
use docmeleon_text::{Page, Sides};

use super::looks::{self, Look, Run, Stand};
use crate::Kind;
use crate::little::{long, part, word};
use crate::objects::{self, Image};

/// Where the text starts, and what places in it that are not of the text itself are counted from.
const TEXT: u32 = 0x100;
/// The stream that a document of Works 3 and 4 is in.
const MAIN: &str = "MN0";
/// The first number of a program for Windows. Those for DOS have 0, 1 and some from 0xd31 on.
const WINDOWS: u16 = 0x4000;

/// Which program a file is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Version {
    /// Works 1 for DOS.
    Dos1,
    /// Works 2 for DOS.
    Dos2,
    /// Works 3 for DOS.
    Dos3,
    /// Works 2 for Windows, the first one there.
    Windows2,
    /// Works 3 for Windows.
    Windows3,
    /// Works 4 for Windows.
    Windows4,
}

/// A text document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
}

/// What is in a document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// The paper, the margins, and where the header and the footer stand.
    pub page: Page,
    /// How far tab stops are from each other where a paragraph has none.
    pub default_tab: Length,
    /// The number of the first page.
    pub first_page: u16,
    /// The first page has no header.
    pub no_first_header: bool,
    /// The first page has no footer.
    pub no_first_footer: bool,
    /// The fonts.
    pub fonts: Vec<Font>,
    /// The text.
    pub main: Vec<Paragraph>,
    /// What stands above it on each page.
    pub header: Band,
    /// What stands below it.
    pub footer: Band,
    /// The notes.
    pub notes: Vec<Vec<Paragraph>>,
    /// The pictures and the objects of other programs.
    pub objects: Vec<Object>,
    /// How many bookmarks there are.
    pub bookmarks: usize,
    /// How many parts were not whole, or not known.
    pub damaged: usize,
}

/// A font.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Font {
    /// What letters say.
    pub code: u8,
    /// 0x10 with serifs, 0x20 without, 0x30 with one width, 0x40 as if written, 0x50 for decoration.
    pub family: u8,
    /// Its name.
    pub name: Vec<u8>,
}

/// A header or a footer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Band {
    /// There is none.
    #[default]
    None,
    /// A line, with codes after `&`.
    Line(Vec<u8>),
    /// Paragraphs, which go before the line if there are both.
    Paragraphs(Vec<Paragraph>),
}

/// A paragraph.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph {
    /// How it stands.
    pub stand: Stand,
    /// What is in it.
    pub pieces: Vec<Piece>,
    /// How its end looks, and with that an empty one.
    pub end: Look,
}

/// Something in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// How it looks.
    pub look: Look,
    /// What it is.
    pub content: Content,
}

/// What can be in a paragraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// Letters, also tabs and the like, in the character set of the program.
    Text(Vec<u8>),
    /// The place of a note: which one it is, and its mark if that is not a number.
    Note(usize, Option<Vec<u8>>),
    /// The place of a picture or an object.
    Object(usize),
    /// Something that Works fills in: 1 a chart or cells of a spreadsheet, 2 the number of the page, 3 the date, 4 the time, 5
    /// the name of the file, 6 the number of the note that this is in, 7 an object that the file does not have.
    Special(u8),
}

/// A picture, or an object of another program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    /// How wide and how high it is.
    pub size: [Length; 2],
    /// It is of another program, and not a picture that was put in the text.
    pub is_object: bool,
    pub(crate) image: Option<Image>,
}

/// The program and the kind of a file, if it is of one of these programs.
pub fn kind(data: &[u8]) -> Option<(Version, Kind)> {
    if ole::is_ole(data) {
        let mut budget = Budget::new(&Limits::default());
        let ole = Ole::open(data, &mut budget).ok()?;
        let main = ole.has(MAIN).then(|| ole.stream(MAIN, &mut budget).ok().flatten()).flatten()?;
        return kind_of(&main.data);
    }
    // Texts of later versions are always in such a file, but sheets are not.
    kind_of(data).filter(|(version, kind)| *kind != Kind::Text || *version < Version::Windows3)
}

fn kind_of(main: &[u8]) -> Option<(Version, Kind)> {
    let build = |number: u16| match number {
        0 => Version::Dos1,
        1 => Version::Dos2,
        _ if number < WINDOWS => Version::Dos3,
        _ if number < 0x4d00 => Version::Windows2,
        _ if number < 0x5000 => Version::Windows3,
        _ => Version::Windows4,
    };
    let number = word(main, 2)?;
    let version = match word(main, 0)? {
        0xfe01 => Some(build(number).min(Version::Windows2)),
        0xfe04 => Some(Version::Windows3),
        0xfe06 => Some(Version::Windows4),
        _ => None,
    };
    if let Some(version) = version {
        // Where the text starts, some with their header and footer and some behind them, and where it ends.
        let (start, end) = (long(main, 0x22)?, long(main, 0x26)?);
        return (TEXT <= start && start <= end).then_some((version, Kind::Text));
    }
    // The others are records, each with a number and a length. The number of the program is in one of the first two.
    let record = |at: usize| Some((word(main, at)?, word(main, at + 2)?));
    let kind = match record(0)? {
        (0 | 0xff, 2) if word(main, 4) == Some(0x404) => Kind::Spreadsheet,
        (0x5420 | 0x54ff, 2) => Kind::Database,
        _ => return None,
    };
    (record(6)? == (0x5405, 2)).then(|| (build(word(main, 10).unwrap_or(0)), kind))
}

/// Whether these bytes are a file of one of these programs, also a spreadsheet or a database.
pub fn is_works(data: &[u8]) -> bool {
    kind(data).is_some()
}

impl<'a> File<'a> {
    /// Takes the bytes of a file for a text document. Spreadsheets and databases give [`Error::NoText`].
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        match kind(data) {
            Some((version, Kind::Text)) => Ok(File { data: Cow::Borrowed(data), version }),
            Some(_) => Err(Error::NoText),
            None => Err(Error::NotThisFormat),
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Which program it is of.
    pub fn version(&self) -> Version {
        self.version
    }

    /// What is in it.
    pub fn parts(&self, limits: &Limits) -> Result<Parts, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts, Error> {
        if !ole::is_ole(&self.data) {
            return parts(&self.data, self.version, None, budget);
        }
        let ole = Ole::open(&self.data, budget)?;
        let main = ole.stream(MAIN, budget)?.ok_or(Error::NotThisFormat)?;
        let mut parts = parts(&main.data, self.version, Some(&ole), budget)?;
        parts.damaged += usize::from(!main.is_whole);
        Ok(parts)
    }
}

/// The part that the head says at a place: where it starts, and how long it is.
fn table(data: &[u8], at: usize) -> &[u8] {
    let found = || part(data, long(data, at)?, word(data, at + 4)?.into());
    found().unwrap_or_default()
}

/// The parts of a document. `ole` has its objects.
fn parts(data: &[u8], version: Version, ole: Option<&Ole<'_>>, budget: &mut Budget) -> Result<Parts, Error> {
    let number = |at: usize| word(data, at).unwrap_or(0);
    let twips = |at: usize| Length::twips(number(at).into());
    let mut out = Parts { first_page: number(0x70), default_tab: twips(0x14), ..Parts::default() };
    let sides = Sides { top: twips(0x64), bottom: twips(0x66), left: twips(0x68), right: twips(0x6a) };
    // Some files of other programs have nothing here.
    if number(0x6c) >= 1440 && number(0x6e) >= 1440 {
        out.page = Page {
            height: twips(0x6c),
            width: twips(0x6e),
            margins: sides,
            gutter: Length::ZERO,
            header: twips(0x76),
            footer: twips(0x78),
        };
    }
    out.no_first_header = number(0x72) == 1;
    out.no_first_footer = number(0x74) == 1;
    // What version 1 has in the places of these is something else.
    let table = |at: usize, since: Version| if version >= since { table(data, at) } else { &[] };
    out.fonts = fonts(table(0x5e, Version::Windows2), budget)?;

    let (looks, bad_looks) = looks::runs(data, table(0x2e, Version::Dos1), budget)?;
    let (stands, bad_stands) = looks::runs(data, table(0x34, Version::Dos1), budget)?;
    let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    let end = long(data, 0x26).unwrap_or(0);
    out.damaged = bad_looks + bad_stands + usize::from(end > len);
    let end = end.min(len).max(TEXT);

    // Places, one more for the end, and 16 bytes with the name of each.
    out.bookmarks = table(0x58, Version::Dos1).len().saturating_sub(4) / 20;
    let marks = table(0x4c, Version::Dos2);
    let texts = table(0x52, Version::Dos2);
    let notes = (marks.len().saturating_sub(4) / 16).min((texts.len() / 4).saturating_sub(1));
    let place = |table: &[u8], n: usize| long(table, 4 * n).unwrap_or(0).saturating_add(TEXT).min(end);
    let things = table(0x80, Version::Windows2);
    let count = things.len().saturating_sub(4) / 40;
    budget.memory(count * size_of::<(u32, Object)>())?;
    let mut objects = Vec::new();
    for n in 0..count {
        let entry = things.get(4 * (count + 1) + 36 * n..).unwrap_or_default();
        objects.push(place(things, n));
        out.objects.push(object(data, entry, ole, budget)?);
    }
    let mut text = Text {
        data,
        looks,
        stands,
        look: 0,
        stand: 0,
        notes: (0..notes).map(|n| place(marks, n)).collect(),
        objects,
        budget,
    };

    let mut start = TEXT;
    let (header, footer) = (long(data, 0x1a).unwrap_or(!0), long(data, 0x1e).unwrap_or(!0));
    if header == TEXT && (TEXT..end).contains(&footer) {
        out.header = Band::Paragraphs(text.paragraphs(TEXT, footer)?);
        // It is one paragraph.
        start = text.end_of_paragraph(footer).min(end);
        out.footer = Band::Paragraphs(text.paragraphs(footer, start)?);
    } else {
        let line = |at: usize| match table(at, Version::Dos1) {
            [] => Band::None,
            line => Band::Line(line.to_vec()),
        };
        (out.header, out.footer) = (line(0x3a), line(0x40));
    }
    let first_note = if notes > 0 { place(texts, 0).max(start) } else { end };
    out.main = text.paragraphs(start, first_note)?;
    for n in 0..notes {
        let (from, to) = (place(texts, n).max(start), place(texts, n + 1));
        out.notes.push(if from < to { text.paragraphs(from, to)? } else { Vec::new() });
    }
    Ok(out)
}

fn fonts(table: &[u8], budget: &mut Budget) -> Result<Vec<Font>, Error> {
    let mut out = Vec::new();
    let mut rest = table;
    while let [code, family, len, after @ ..] = rest {
        let Some((name, after)) = after.split_at_checked((*len).into()) else { break };
        budget.memory(size_of::<Font>() + name.len())?;
        out.push(Font { code: *code, family: *family, name: name.to_vec() });
        rest = after;
    }
    Ok(out)
}

/// What an entry of 36 bytes says: the kind; its size as it was and as it is now; how long its data is and where.
fn object(data: &[u8], entry: &[u8], ole: Option<&Ole<'_>>, budget: &mut Budget) -> Result<Object, Error> {
    let side = |at: usize| word(entry, at).unwrap_or(0);
    let size = [10, 12].map(|at| if side(at) > 0 { side(at) } else { side(at - 4) });
    let found = long(entry, 14).zip(long(entry, 18)).and_then(|(len, at)| part(data, at, len));
    let found = found.unwrap_or_default();
    // 0x40 may say that it has a paragraph of its own.
    let is_object = side(0) & 0xf == 4;
    let image = match (is_object, ole) {
        (false, _) => objects::metafile(found, budget)?,
        (true, None) => objects::old_object(found, budget)?,
        (true, Some(ole)) => match (found.starts_with(b"MO"), long(found, 2)) {
            (true, Some(number)) => objects::object(ole, &format!("MatOST/MatadorObject{number}"), budget)?,
            _ => None,
        },
    };
    Ok(Object { size: size.map(|side| Length::twips(side.into())), is_object, image })
}

/// A text with what is said of it.
struct Text<'d, 'b> {
    data: &'d [u8],
    looks: Vec<Run<'d>>,
    stands: Vec<Run<'d>>,
    /// The runs that were the last.
    look: usize,
    stand: usize,
    /// Where the marks of the notes are.
    notes: Vec<u32>,
    objects: Vec<u32>,
    budget: &'b mut Budget,
}

/// The run that a place is in, or else the first after it.
fn seek(runs: &[Run<'_>], from: usize, at: u32) -> usize {
    match runs.get(from) {
        Some(run) if run.start <= at && at < run.end => from,
        _ => runs.partition_point(|run| run.end <= at),
    }
}

impl Text<'_, '_> {
    /// How the letters from here on look, up to a place.
    fn look_at(&mut self, at: u32) -> (Look, u32) {
        self.look = seek(&self.looks, self.look, at);
        match self.looks.get(self.look) {
            Some(run) if run.start <= at => (Look::parse(run.bytes), run.end),
            Some(run) => (Look::default(), run.start),
            None => (Look::default(), u32::MAX),
        }
    }

    fn end_of_paragraph(&mut self, at: u32) -> u32 {
        self.stand = seek(&self.stands, self.stand, at);
        self.stands.get(self.stand).filter(|run| run.start <= at).map_or(at, |run| run.end)
    }

    fn paragraphs(&mut self, from: u32, to: u32) -> Result<Vec<Paragraph>, Error> {
        let mut out = Vec::new();
        let mut at = from;
        while at < to {
            self.stand = seek(&self.stands, self.stand, at);
            let (stand, limit) = match self.stands.get(self.stand) {
                Some(run) if run.start <= at => (Stand::parse(run.bytes), run.end),
                Some(run) => (Stand { is_whole: true, ..Stand::default() }, run.start),
                None => (Stand { is_whole: true, ..Stand::default() }, to),
            };
            let text = &self.data[at as usize..limit.min(to) as usize];
            self.budget.work(text.len() + 8)?;
            self.budget.memory(size_of::<Paragraph>() + size_of_val(&stand.tabs[..]))?;
            let len = text.windows(2).position(|two| two == b"\r\n");
            let next = at + len.map_or(text.len(), |len| len + 2) as u32;
            let mut paragraph = Paragraph { stand, ..Paragraph::default() };
            self.pieces(at, at + len.unwrap_or(text.len()) as u32, &mut paragraph.pieces)?;
            paragraph.end = self.look_at(next - 1).0;
            out.push(paragraph);
            at = next;
        }
        Ok(out)
    }

    fn pieces(&mut self, from: u32, to: u32, out: &mut Vec<Piece>) -> Result<(), Error> {
        let mut at = from;
        while at < to {
            let (look, end) = self.look_at(at);
            let end = end.min(to);
            let run = &self.data[at as usize..end as usize];
            let plain = Look { special: false, ..look };
            // A note has its place in a list, whatever stands there.
            let next_note = self.notes.partition_point(|&note| note < at);
            let note =
                self.notes.get(next_note).filter(|&&note| note < end).map(|&note| (note - at) as usize);
            self.budget.memory(size_of::<Piece>())?;
            let (len, content) = if note == Some(0) {
                // A mark of the user's own is what looks the same.
                let after = self.notes.get(next_note + 1).map_or(run.len(), |&next| (next - at) as usize);
                let mark = (!look.special).then(|| run[..after.clamp(1, run.len())].to_vec());
                (mark.as_ref().map_or(1, Vec::len), Content::Note(next_note, mark))
            } else if look.special && run[0] < 0x20 {
                let content = match (run[0], self.objects.binary_search(&at)) {
                    (7, Ok(object)) => Content::Object(object),
                    (code, _) => Content::Special(code),
                };
                (1, content)
            } else {
                let special = run.iter().position(|&b| look.special && b < 0x20).unwrap_or(run.len());
                let len = note.unwrap_or(run.len()).min(special);
                self.budget.memory(len)?;
                (len, Content::Text(run[..len].to_vec()))
            };
            out.push(Piece { look: plain, content });
            at += len as u32;
        }
        Ok(())
    }
}
