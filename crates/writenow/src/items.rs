//! What is in a text: letters, and between them marks and records.

use docmeleon_core::{Budget, Error};

use crate::records::{Coded, Other, Spaced, can_be};

/// Bytes with a meaning of their own.
pub(crate) mod code {
    /// The next byte has the low half of one from 0xf0 on.
    pub(crate) const ESCAPE: u8 = 0xf0;
    pub(crate) const SOFT_HYPHEN: u8 = 0xf3;
    pub(crate) const NOTE: u8 = 0xf4;
    pub(crate) const HEADER: u8 = 0xf5;
    pub(crate) const FOOTER: u8 = 0xf6;
    /// The end of a record.
    pub(crate) const END: u8 = 0xf7;
    /// From here on they start a record.
    pub(crate) const RECORD: u8 = 0xf8;
    pub(crate) const TABLE: u8 = 0xfa;
    pub(crate) const LEADER: u8 = 0xfb;
    pub(crate) const RULER: u8 = 0xfc;
    pub(crate) const FIELD: u8 = 0xfd;
    pub(crate) const PICTURE: u8 = 0xfe;
    pub(crate) const LOOK: u8 = 0xff;
}

/// A piece of what is in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// Letters in Mac OS Roman, with tabs, and a carriage return at the end of each paragraph.
    Letters(Vec<u8>),
    /// A character that Mac OS Roman does not have. WriteNow shows the byte that is there for it, a `?` as a rule; what it is comes from
    /// a record that WriteThen leaves in the file.
    Other {
        /// The byte.
        shown: u8,
        /// The character.
        character: char,
    },
    /// The space around the paragraph that ends next, or the table that starts next. It is of WriteThen too: WriteNow has none.
    Space(Space),
    /// Where a word may be parted.
    SoftHyphen,
    /// A footnote hangs here.
    Note,
    /// From this page on there is another header.
    Header,
    /// From this page on there is another footer.
    Footer,
    /// Letters look like this from here on. Of two in a row, the first is for what will be typed there.
    Look(Look),
    /// Paragraphs stand like this from here on.
    Ruler(Ruler),
    /// Something that WriteNow fills in: 0 the page number, 1 the date, 2 the time, 3 the number of the footnote that it is in.
    Field(u8),
    /// A tab whose room is filled with this letter.
    Leader(u8),
    /// A picture.
    Picture(Placed),
    /// A table starts.
    Table(Cell),
    /// A cell of the table starts.
    Cell(Cell),
    /// The table ends.
    EndTable,
    /// A mark or a record that is not known. A file that is made of parts is without it.
    Unknown(u8),
}

/// The space around a paragraph, in twentieths of a point, as WriteThen has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Space {
    /// Above it.
    pub above: u16,
    /// Below it.
    pub below: u16,
    /// There is none between it and one of the same style.
    pub none_between: bool,
}

impl Space {
    /// The most that there can be.
    pub const MOST: u16 = 31_680;
}

/// How letters look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    /// The font: its place in [`crate::Parts::fonts`].
    pub font: u16,
    /// In points.
    pub size: u16,
    /// 1 bold, 2 italic, 4 underline, 8 outline, 16 shadow, 32 condense, 64 extend.
    pub style: u8,
    /// 128 for a line through them.
    pub strike: u8,
    /// Other lines below them: 2 double, 4 thick, 8 grey, 16 dark grey, 32 dashes, 64 dots.
    pub underline: u8,
    /// The colour: its place in [`crate::Parts::colors`].
    pub color: u8,
    /// So many points higher, or lower if negative.
    pub shift: i16,
    /// The style of a footnote's number, 5, or of the reference to it, 6; or 0.
    pub note_style: u8,
    /// The number of a style of characters that the user made, or 0.
    pub char_style: u8,
    /// The number of the paragraph's style.
    pub para_style: u8,
}

impl Look {
    pub(crate) fn parse(r: &[u8]) -> Option<Look> {
        let r: &[u8; 14] = r.get(..14)?.try_into().ok()?;
        Some(Look {
            font: u16::from_be_bytes([r[0], r[1]]),
            size: u16::from_be_bytes([r[2], r[3]]),
            style: r[4],
            strike: r[5],
            underline: r[6],
            color: r[7],
            shift: i16::from_be_bytes([r[8], r[9]]),
            note_style: r[10],
            char_style: r[11],
            para_style: r[12],
        })
    }

    pub(crate) fn bytes(&self) -> [u8; 14] {
        let [font, size, shift] = [self.font, self.size, self.shift as u16].map(u16::to_be_bytes);
        let Look { style, strike, underline, color, note_style, char_style, para_style, .. } = *self;
        [
            font[0], font[1], size[0], size[1], style, strike, underline, color, shift[0], shift[1],
            note_style, char_style, para_style, 0,
        ]
    }
}

/// How lines stand between the margins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment {
    /// At the left margin.
    #[default]
    Left,
    /// From margin to margin.
    Justify,
    /// In the middle.
    Center,
    /// At the right margin.
    Right,
}

/// A ruler. Its places are in points, from the edges of the paper, of the column or of the cell that the text is in.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Ruler {
    /// The number of the paragraph's style; 0 for that of the text it is in.
    pub style: u8,
    /// Where lines start.
    pub left: i16,
    /// Where they end, from the right edge.
    pub right: i16,
    /// Where the first line of a paragraph starts.
    pub first: i16,
    /// From line to line.
    pub spacing: u16,
    /// It is that also where letters are too high for it.
    pub fixed: bool,
    /// How lines stand.
    pub alignment: Alignment,
    /// The tab stops.
    pub tabs: Vec<Tab>,
}

/// A tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Tab {
    /// Its place, below 16,384.
    pub position: u16,
    /// What text does there.
    pub kind: TabKind,
}

impl Tab {
    /// As it is in a file.
    pub(crate) fn word(self) -> u16 {
        self.position << 2 | self.kind as u16
    }
}

/// What text does at a tab stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabKind {
    /// It starts there.
    #[default]
    Left,
    /// It has its middle there.
    Center,
    /// It ends there.
    Right,
    /// It has its decimal point there.
    Decimal,
}

pub(crate) fn alignment(code: u8) -> Alignment {
    use Alignment::*;
    [Left, Justify, Center, Right][usize::from(code & 3)]
}

pub(crate) fn tabs(fields: &[u8]) -> Vec<Tab> {
    use TabKind::*;
    let tab = |b: &[u8; 2]| {
        let word = u16::from_be_bytes(*b);
        Tab { position: word >> 2, kind: [Left, Center, Right, Decimal][usize::from(word & 3)] }
    };
    fields.as_chunks::<2>().0.iter().map(tab).collect()
}

/// The bit of a fixed line spacing beside the alignment.
pub(crate) const FIXED: u8 = 0x80;

impl Ruler {
    pub(crate) fn parse(r: &[u8]) -> Option<Ruler> {
        let f = r.get(..18)?;
        let word = |at: usize| i16::from_be_bytes([f[at], f[at + 1]]);
        Some(Ruler {
            style: f[0],
            left: word(2),
            right: word(4),
            first: word(6),
            spacing: word(8) as u16,
            fixed: f[16] & FIXED != 0,
            alignment: alignment(f[16]),
            tabs: tabs(&r[18..]),
        })
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut out = vec![self.style, 0];
        for word in [self.left as u16, self.right as u16, self.first as u16, self.spacing, 0, 0, 0] {
            out.extend(word.to_be_bytes());
        }
        out.extend([self.alignment as u8 | if self.fixed { FIXED } else { 0 }, 0]);
        out.extend(self.tabs.iter().flat_map(|tab| tab.word().to_be_bytes()));
        out
    }
}

/// A picture where it stands. A rectangle is a top, left, bottom and right in points, from where it stands on the line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Placed {
    /// Which: its place in [`crate::Parts::pictures`].
    pub picture: u16,
    /// How high and how wide it is itself.
    pub size: [u16; 2],
    /// Where it is drawn, as large as that.
    pub drawn: [i16; 4],
    /// The part that shows, and that takes room on the line.
    pub shown: [i16; 4],
    /// How much larger it was made with the mouse, down and across, in 65,536ths.
    pub scale: [u32; 2],
}

/// The number of the first picture in a file.
const FIRST_PICTURE: u16 = 8;
const PLACED: usize = 54;

impl Placed {
    /// One that is so high and wide, and all of it.
    pub(crate) fn whole(picture: u16, size: [u16; 2]) -> Placed {
        let [height, width] = size.map(|n| n.min(i16::MAX as u16) as i16);
        let all = [-height, 0, 0, width];
        Placed { picture, size, drawn: all, shown: all, scale: [1 << 16; 2] }
    }

    fn parse(r: &[u8]) -> Option<Placed> {
        let word = |at: usize| u16::from_be_bytes([r[at], r[at + 1]]);
        let rectangle = |at: usize| [0, 2, 4, 6].map(|i| word(at + i) as i16);
        let scale = |at: usize| u32::from(word(at)) << 16 | u32::from(word(at + 2));
        if r.len() < PLACED {
            return None;
        }
        Some(Placed {
            picture: word(52).checked_sub(FIRST_PICTURE)?,
            size: [word(4), word(6)],
            drawn: rectangle(8),
            shown: rectangle(16),
            scale: [scale(24), scale(28)],
        })
    }

    fn bytes(&self) -> [u8; PLACED] {
        let mut out = [0; PLACED];
        let mut put = |at: usize, bytes: &[u8]| out[at..at + bytes.len()].copy_from_slice(bytes);
        put(4, &self.size.map(u16::to_be_bytes).concat());
        put(8, &self.drawn.map(i16::to_be_bytes).concat());
        put(16, &self.shown.map(i16::to_be_bytes).concat());
        put(24, &self.scale.map(u32::to_be_bytes).concat());
        // 1 in every document, and the kind of block that the picture is in.
        put(48, &[0, 1, 0, 14]);
        put(52, &self.picture.saturating_add(FIRST_PICTURE).to_be_bytes());
        out
    }
}

/// A table, or a cell of one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cell {
    /// Whether it was chosen when the document was saved.
    pub state: u8,
    /// Its colour: a place in [`crate::Parts::colors`].
    pub fill: u8,
    /// The lines along its top, right, bottom and left: 0 for none, 1 for one, 3 thick, 5 double, 0x11 dots, 0xe1 a hairline. Bits of
    /// these are in what a cell has of a line that another cell has too.
    pub lines: [u8; 4],
    /// Its top, left, bottom and right in points, from those of the table. Cells beside each other have the line between them in both.
    pub place: [i16; 4],
}

const CELL: usize = 28;

impl Cell {
    fn parse(r: &[u8]) -> Option<Cell> {
        let r = r.get(..CELL)?;
        let word = |at: usize| i16::from_be_bytes([r[at], r[at + 1]]);
        Some(Cell {
            state: r[1],
            fill: r[3],
            lines: [r[4], r[6], r[8], r[10]],
            place: [word(18), word(20), word(22), word(24)],
        })
    }

    fn bytes(&self, kind: u8) -> [u8; CELL] {
        let mut out = [0; CELL];
        (out[0], out[1], out[3]) = (kind, self.state, self.fill);
        self.lines.iter().enumerate().for_each(|(i, &line)| out[4 + 2 * i] = line);
        out[18..26].copy_from_slice(&self.place.map(i16::to_be_bytes).concat());
        out
    }
}

/// Goes through the bytes of a text.
pub(crate) struct Bytes<'t> {
    pub text: &'t [u8],
    pub at: usize,
}

/// What is next in the bytes of a text.
pub(crate) enum Next {
    Letter(u8),
    Mark(u8),
    /// A record: its code and its bytes.
    Record(u8, Vec<u8>),
    /// Something that is not whole.
    Broken,
}

impl Bytes<'_> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.text.get(self.at)?;
        self.at += 1;
        if byte != code::ESCAPE {
            return Some(byte);
        }
        let low = *self.text.get(self.at)?;
        self.at += 1;
        Some(0xf0 | low & 0x0f)
    }

    /// `None` at the end.
    pub(crate) fn next(&mut self, budget: &mut Budget) -> Result<Option<Next>, Error> {
        let Some(&first) = self.text.get(self.at) else { return Ok(None) };
        match first {
            0..=code::ESCAPE => return Ok(Some(self.byte().map_or(Next::Broken, Next::Letter))),
            code::END => {
                self.at += 1;
                return Ok(Some(Next::Broken));
            }
            _ => self.at += 1,
        }
        if first < code::RECORD {
            return Ok(Some(Next::Mark(first)));
        }
        let rest = &self.text[self.at..];
        let Some(len) = rest.iter().position(|&b| b == code::END) else {
            // What follows cannot be told from the record.
            self.at = self.text.len();
            return Ok(Some(Next::Broken));
        };
        budget.memory(len)?;
        let mut fields = Vec::with_capacity(len);
        let end = self.at + len;
        while self.at < end {
            match self.byte() {
                Some(byte) => fields.push(byte),
                None => break,
            }
        }
        self.at = end + 1;
        Ok(Some(Next::Record(first, fields)))
    }
}

/// What is known of a text beside its bytes, and how many paragraphs and tables there were.
pub(crate) struct Known<'k> {
    others: std::iter::Peekable<std::slice::Iter<'k, Other>>,
    spaces: std::iter::Peekable<std::slice::Iter<'k, Spaced>>,
    number: usize,
}

impl<'k> Known<'k> {
    pub(crate) fn new((others, spaces): &'k (Vec<Other>, Vec<Spaced>)) -> Known<'k> {
        Known { others: others.iter().peekable(), spaces: spaces.iter().peekable(), number: 0 }
    }
}

/// Puts items one after the other: letters that follow each other are one.
pub(crate) struct Items<'b> {
    pub out: Vec<Item>,
    pub budget: &'b mut Budget,
}

impl Items<'_> {
    pub(crate) fn letter(&mut self, letter: u8) -> Result<(), Error> {
        if let Some(Item::Letters(letters)) = self.out.last_mut() {
            letters.push(letter);
            return Ok(());
        }
        self.put(Item::Letters(vec![letter]))
    }

    /// A letter that starts at this place, of which more can be known.
    pub(crate) fn known_letter(&mut self, letter: u8, at: usize, known: &mut Known<'_>) -> Result<(), Error> {
        while known.others.next_if(|other| other.0 < at).is_some() {}
        if let Some(&(_, character)) = known.others.next_if(|other| other.0 == at)
            && can_be(letter, character)
        {
            return self.put(Item::Other { shown: letter, character });
        }
        if letter == b'\r' {
            self.space(known)?;
        }
        self.letter(letter)
    }

    /// The space of the paragraph or the table that comes next in the count.
    fn space(&mut self, known: &mut Known<'_>) -> Result<(), Error> {
        known.number += 1;
        match known.spaces.next_if(|space| space.0 + 1 == known.number) {
            Some(&(_, space)) => self.put(Item::Space(space)),
            None => Ok(()),
        }
    }

    pub(crate) fn put(&mut self, item: Item) -> Result<(), Error> {
        self.budget.memory(size_of::<Item>() + 16)?;
        self.out.push(item);
        Ok(())
    }

    pub(crate) fn mark(&mut self, mark: u8) -> Result<(), Error> {
        self.put(match mark {
            code::SOFT_HYPHEN => Item::SoftHyphen,
            code::NOTE => Item::Note,
            code::HEADER => Item::Header,
            code::FOOTER => Item::Footer,
            _ => Item::Unknown(mark),
        })
    }
}

/// What is in the bytes of a text of WriteNow 3 and 4, and how much of it is damaged.
pub(crate) fn parse(
    text: &[u8],
    mut known: Known<'_>,
    budget: &mut Budget,
) -> Result<(Vec<Item>, usize), Error> {
    budget.memory(text.len())?;
    budget.work(text.len())?;
    let mut bytes = Bytes { text, at: 0 };
    let mut items = Items { out: Vec::new(), budget };
    let mut damaged = 0;
    loop {
        let at = bytes.at;
        let Some(next) = bytes.next(items.budget)? else { break };
        let (code, r) = match next {
            Next::Letter(letter) => {
                items.known_letter(letter, at, &mut known)?;
                continue;
            }
            Next::Mark(mark) => {
                items.mark(mark)?;
                continue;
            }
            Next::Record(code, r) => (code, r),
            Next::Broken => {
                damaged += 1;
                continue;
            }
        };
        let item = match code {
            code::LOOK => Look::parse(&r).map(Item::Look),
            code::RULER => Ruler::parse(&r).map(Item::Ruler),
            code::FIELD => r.first().map(|&what| Item::Field(what)),
            code::LEADER => r.first().map(|&letter| Item::Leader(letter)),
            code::PICTURE => Placed::parse(&r).map(Item::Picture),
            code::TABLE => match r.first() {
                Some(0) => Some(Item::EndTable),
                Some(1) => {
                    let table = Cell::parse(&r).map(Item::Table);
                    if table.is_some() {
                        items.space(&mut known)?;
                    }
                    table
                }
                Some(2) => Cell::parse(&r).map(Item::Cell),
                _ => None,
            },
            _ => Some(Item::Unknown(code)),
        };
        damaged += usize::from(item.is_none());
        item.map_or(Ok(()), |item| items.put(item))?;
    }
    Ok((items.out, damaged))
}

/// The bytes of a text, as WriteNow 4 has them.
/// The bytes of a text of WriteNow 3 and 4.
pub(crate) fn bytes(items: &[Item]) -> Coded {
    let put = |item: &Item, out: &mut Vec<u8>| match item {
        Item::Look(look) => record(code::LOOK, &look.bytes(), out),
        Item::Ruler(ruler) => record(code::RULER, &ruler.bytes(), out),
        Item::Field(what) => record(code::FIELD, &[*what], out),
        Item::Leader(letter) => record(code::LEADER, &[*letter], out),
        Item::Picture(placed) => record(code::PICTURE, &placed.bytes(), out),
        Item::Table(cell) => record(code::TABLE, &cell.bytes(1), out),
        Item::Cell(cell) => record(code::TABLE, &cell.bytes(2), out),
        Item::EndTable => record(code::TABLE, &[0], out),
        _ => {}
    };
    coded(items, put)
}

/// The bytes of a text, of which `put` adds those of a record: these are not the same in all versions.
pub(crate) fn coded(items: &[Item], mut put: impl FnMut(&Item, &mut Vec<u8>)) -> Coded {
    let mut coded = Coded::default();
    // The space that was said last, and how many paragraphs and tables there were.
    let (mut space, mut number) = (Space::default(), 0);
    for item in items {
        let ends = match item {
            Item::Letters(letters) => letters.iter().filter(|&&letter| letter == b'\r').count(),
            Item::Table(_) => 1,
            Item::Space(said) => {
                space = *said;
                0
            }
            _ => 0,
        };
        if ends > 0 {
            let space = std::mem::take(&mut space);
            if space != Space::default() {
                coded.spaces.push((number, space));
            }
            number += ends;
        }
        let out = &mut coded.bytes;
        match item {
            Item::Space(_) => {}
            Item::Other { shown, character } => {
                coded.others.push((out.len(), *character));
                escaped(&[*shown], out);
            }
            Item::Letters(letters) => escaped(letters, out),
            Item::SoftHyphen => out.push(code::SOFT_HYPHEN),
            Item::Note => out.push(code::NOTE),
            Item::Header => out.push(code::HEADER),
            Item::Footer => out.push(code::FOOTER),
            Item::Look(_)
            | Item::Ruler(_)
            | Item::Field(_)
            | Item::Leader(_)
            | Item::Picture(_)
            | Item::Table(_)
            | Item::Cell(_)
            | Item::EndTable => put(item, out),
            // What it was is not here.
            Item::Unknown(_) => {}
        }
    }
    coded
}

fn escaped(bytes: &[u8], out: &mut Vec<u8>) {
    for &byte in bytes {
        match byte {
            code::ESCAPE.. => out.extend([code::ESCAPE, byte & 0x0f]),
            _ => out.push(byte),
        }
    }
}

pub(crate) fn record(code: u8, fields: &[u8], out: &mut Vec<u8>) {
    out.push(code);
    escaped(fields, out);
    out.push(code::END);
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    #[test]
    fn what_is_written_is_read() {
        let look = Look {
            font: 2,
            size: 247,
            style: 0xff,
            shift: -4,
            char_style: 8,
            para_style: 1,
            ..Look::default()
        };
        let ruler = Ruler {
            left: 72,
            right: -3,
            first: 90,
            spacing: 16,
            fixed: true,
            alignment: Alignment::Right,
            tabs: vec![Tab { position: 252, kind: TabKind::Decimal }],
            ..Ruler::default()
        };
        let cell = Cell { fill: 7, lines: [1, 0xf7, 3, 0xe1], place: [0, 233, 22, 467], state: 5 };
        let space = |above| Item::Space(Space { above, below: 40, none_between: above > 99 });
        let all = [
            Item::Letters(b"Alpha\t\xf0\xf7\xff\rA ".to_vec()),
            Item::Other { shown: b'?', character: 'ł' },
            space(120),
            Item::Letters(b"\r".to_vec()),
            Item::Look(look),
            Item::SoftHyphen,
            Item::Ruler(ruler),
            Item::Note,
            Item::Header,
            Item::Footer,
            Item::Field(3),
            Item::Leader(0xfa),
            Item::Picture(Placed { shown: [-50, 10, 0, 70], ..Placed::whole(3, [60, 100]) }),
            space(20),
            Item::Table(cell),
            Item::Cell(cell),
            space(0),
            Item::Letters(b"\r".to_vec()),
            Item::EndTable,
        ];
        let mut budget = Budget::new(&Limits::default());
        let Coded { bytes, others, spaces } = bytes(&all);
        assert_eq!(others.len(), 1);
        assert_eq!(spaces.iter().map(|space| space.0).collect::<Vec<_>>(), [1, 2, 3]);
        let known = (others, spaces);
        assert_eq!(parse(&bytes, Known::new(&known), &mut budget).unwrap(), (all.to_vec(), 0));
    }

    #[test]
    fn broken_records() {
        let nothing = Default::default();
        let parse =
            |text: &[u8]| parse(text, Known::new(&nothing), &mut Budget::new(&Limits::default())).unwrap();
        // One without an end, one that is too short, an end by itself, one that is not known.
        assert_eq!(parse(b"a\xff\0\0b"), (vec![Item::Letters(b"a".to_vec())], 1));
        assert_eq!(parse(b"a\xff\0\0\xf7b\xf7"), (vec![Item::Letters(b"ab".to_vec())], 2));
        assert_eq!(parse(b"\xf9\x04\xf7\xf0"), (vec![Item::Unknown(0xf9)], 1));
    }
}
