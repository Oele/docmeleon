//! The parts of a file, and the numbers in them.

use std::borrow::Cow;

use docmeleon_core::Error;

/// What a document of the word processor begins with. Spreadsheets and databases have another number behind the first two letters.
const START: &[u8] = b"10\0\x01\0\x10";
/// The page: its width and height, and the margins at the left, the right, the top and the bottom.
const PAGE: usize = 0x22;
/// The header and the footer: the text, a font, and how far they are from the edge of the paper.
const HEADER: usize = 0x52;
const FOOTER: usize = 0xc8;
const BAND: usize = 0x76;
/// How long the names of fonts can be.
const NAME: usize = 32;
/// Counts, with their own length before them, and where the lists begin.
const COUNTS: usize = 0x13e;
const COUNTS_LEN: u16 = 26;
const LISTS: usize = 0x172;
/// How long the entries of the lists are.
const LINE: usize = 16;
const PARAGRAPH: usize = 32;
const FIELD: usize = 54;
const OBJECT: usize = 176;
const NOTE: usize = 144;
const FONT: usize = 4 + NAME;
/// The kinds of objects that have a file with them, or the head of one.
const METAFILE: u8 = 5;
const IMAGE: u8 = 6;
/// The end of a paragraph.
const END: u8 = 0x0a;
/// A new look, and how long it is with its number.
const LOOK: u8 = 0;
const LOOK_LEN: usize = 8;
/// A field of a database.
const MERGED: u8 = 1;

/// A document of the word processor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// What is in a file after its head.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// The paragraphs, with their text.
    pub paragraphs: Vec<Paragraph<'a>>,
    /// Pictures, lines and boxes.
    pub objects: Vec<Object<'a>>,
    /// Notes that the program shows as a sign on the page: where each begins in the file, and its text.
    pub notes: Vec<(usize, &'a [u8])>,
    /// The fonts.
    pub fonts: Vec<Font<'a>>,
    /// Where the file is not what it should be, if there is such a place.
    pub broken: Option<usize>,
}

/// How letters look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Look {
    /// The number of the font.
    pub font: u16,
    /// Points.
    pub size: u16,
    /// Bits: 1 bold, 2 light, 4 italic, 8 underlined, 0x10 outline, 0x20 shadow, 0x40 higher, 0x80 lower.
    pub face: u16,
}

/// A paragraph. Lengths are in dots, of which 640 are 7 inches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paragraph<'a> {
    /// Where its text begins in the file.
    pub place: usize,
    /// The left edge of its first line, from the left edge of the text on the page.
    pub first: i16,
    /// That of the others.
    pub left: i16,
    /// The right edge, from there as well.
    pub right: i16,
    /// Along which edge its lines are: 1 the left one, 2 the right one, 4 neither, 8 both.
    pub alignment: u8,
    /// How far its lines are apart: 1 one line, 2 one and a half.
    pub spacing: u8,
    /// So many points more, or less.
    pub leading: i16,
    /// How its letters look, up to the first new look in it.
    pub look: Look,
    /// How high the highest of its lines is, in dots.
    pub height: u16,
    /// How high all its lines are together, in dots.
    pub whole_height: u32,
    /// Whether the user made a new page begin with it.
    pub is_on_new_page: bool,
    /// Whether that is so with another of its lines.
    pub has_new_page: bool,
    /// Its tab stops: where they are, with what they are in the highest two bits.
    pub stops: Vec<u16>,
    /// The fields of a database that its text has.
    pub fields: Vec<MergeField<'a>>,
    /// Its text. [`pieces`] takes it apart.
    pub text: &'a [u8],
}

/// A field of a database, for which the text of a paragraph has a sign.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MergeField<'a> {
    /// Where the sign is in the text.
    pub place: u32,
    /// The file of the database.
    pub file: &'a [u8],
    /// The name of the field.
    pub name: &'a [u8],
}

/// Something that stands on a page beside the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Object<'a> {
    /// Where it begins in the file.
    pub place: usize,
    /// What it is: 1 a line, 3 and 4 boxes, 5 a metafile of GEM, 6 an image of GEM.
    pub kind: u8,
    /// Its left and its top edge, in dots from the start of the text, and how wide and high it is.
    pub edges: [i32; 4],
    /// The metafile, or the head of the image.
    pub data: &'a [u8],
}

/// A font of the list at the end of a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Font<'a> {
    /// The number that looks have for it.
    pub number: u32,
    /// Its name, with its style: `Swiss 721 Bold`.
    pub name: &'a [u8],
}

/// The header or the footer of all pages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Band<'a> {
    /// Its text: `#L`, `#C` and `#R` begin what is at the left, in the middle and at the right, and `#P` is the number of the page.
    pub text: &'a [u8],
    /// The name of its font.
    pub font: &'a [u8],
    /// How its letters look.
    pub look: Look,
    /// How far it is from the edge of the paper, in quarters of an inch.
    pub distance: f64,
}

/// A piece of the text of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    /// Letters and tabs.
    Letters(&'a [u8]),
    /// How the letters look from here on.
    Look(Look),
    /// A field of a database.
    Field,
    /// Something that is not known.
    Unknown,
}

/// Whether the bytes are those of a document of the word processor of Atari Works.
pub fn is_atari_works(data: &[u8]) -> bool {
    data.starts_with(START) && data.len() >= LISTS && word(data, COUNTS) == COUNTS_LEN
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_atari_works(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// The width and the height of the paper, and the margins at the left, the right, the top and the bottom; in quarters of an inch.
    pub fn page(&self) -> [f64; 6] {
        std::array::from_fn(|at| real(&self.data, PAGE + 8 * at))
    }

    /// The header and the footer.
    pub fn bands(&self) -> [Band<'_>; 2] {
        [HEADER, FOOTER].map(|from| {
            const FONT: usize = 72;
            let data = &self.data[from..from + BAND];
            Band {
                text: until_nought(&data[..FONT]),
                font: until_nought(&data[FONT..FONT + NAME]),
                look: Look::parse(&data[FONT + NAME..]),
                distance: real(data, FONT + NAME + 6),
            }
        })
    }

    /// The number of the first page.
    pub fn first_page(&self) -> u16 {
        word(&self.data, COUNTS + 4)
    }

    /// What follows the head, as far as it is there.
    pub fn parts(&self) -> Parts<'_> {
        let mut parts = Parts::default();
        if let Err(place) = self.lists(&mut parts) {
            parts.broken = Some(place);
        }
        parts
    }

    /// Reads one part after the other, up to the place where one is not there.
    fn lists<'b>(&'b self, parts: &mut Parts<'b>) -> Result<(), usize> {
        let count = |at: usize| usize::from(word(&self.data, COUNTS + at));
        let [paragraphs, lines, objects, fonts, notes] = [8, 10, 12, 16, 18].map(count);
        let mut rest = Rest { data: &self.data, at: LISTS };
        let lines = rest.take(lines * LINE)?.as_chunks::<LINE>().0;
        let (mut line, mut lens) = (0, Vec::new());
        for _ in 0..paragraphs {
            let entry = rest.take(PARAGRAPH)?;
            let [stops, len, fields, end] = [6, 20, 22, 30].map(|at| usize::from(word(entry, at)));
            let own = lines.get(line..end).unwrap_or_default();
            line = end.max(line);
            let stops = rest.take(2 * stops)?.as_chunks::<2>().0.iter().map(|stop| u16::from_be_bytes(*stop));
            let stops = stops.collect();
            let field = |field: &'b [u8; FIELD]| MergeField {
                place: long(field, 0) as u32,
                file: until_nought(&field[8..22]),
                name: until_nought(&field[22..]),
            };
            let fields = rest.take(fields * FIELD)?.as_chunks::<FIELD>().0.iter().map(field).collect();
            lens.push(len);
            parts.paragraphs.push(Paragraph {
                first: signed(entry, 0),
                left: signed(entry, 2),
                right: signed(entry, 4),
                spacing: entry[8] >> 4,
                alignment: entry[8] & 15,
                look: Look::parse(&entry[10..]),
                leading: signed(entry, 16),
                height: own.iter().map(|line| word(line, 8)).max().unwrap_or(0),
                whole_height: own.iter().map(|line| u32::from(word(line, 8))).sum(),
                is_on_new_page: own.first().is_some_and(begins_page),
                has_new_page: own.iter().skip(1).any(begins_page),
                stops,
                fields,
                ..Paragraph::default()
            });
        }
        for _ in 0..objects {
            let place = rest.at;
            let entry = rest.take(OBJECT)?;
            let kind = entry[2];
            let mut object = Object {
                place,
                kind,
                edges: [
                    signed(entry, 4).into(),
                    long(entry, 6),
                    signed(entry, 10).into(),
                    signed(entry, 12).into(),
                ],
                data: &[],
            };
            if let METAFILE | IMAGE = kind {
                object.data = rest.sized()?;
            }
            parts.objects.push(object);
        }
        for _ in 0..notes {
            let place = rest.at;
            let len = long(rest.data.get(place..).unwrap_or_default(), 2);
            rest.take(NOTE)?;
            parts.notes.push((place, rest.take(usize::try_from(len).unwrap_or(usize::MAX))?));
        }
        for (paragraph, len) in parts.paragraphs.iter_mut().zip(lens) {
            paragraph.place = rest.at;
            paragraph.text = rest.take(len)?;
            if rest.take(1)? != [END] {
                return Err(paragraph.place + len);
            }
        }
        for _ in 0..fonts {
            let entry = rest.take(FONT)?;
            parts.fonts.push(Font { number: long(entry, 0) as u32, name: until_nought(&entry[4..]) });
        }
        Ok(())
    }
}

/// Whether the user made a new page begin with a line. Bit 1 says that one begins, 2 that it is the user's.
fn begins_page(line: &[u8; LINE]) -> bool {
    line[1] & 2 != 0
}

/// What of a file was not read yet.
struct Rest<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Rest<'a> {
    /// So many bytes, or where they are not.
    fn take(&mut self, len: usize) -> Result<&'a [u8], usize> {
        let taken = self.data.get(self.at..).and_then(|rest| rest.get(..len)).ok_or(self.at)?;
        self.at += len;
        Ok(taken)
    }

    /// Bytes with their length before them.
    fn sized(&mut self) -> Result<&'a [u8], usize> {
        let place = self.at;
        let len = usize::try_from(long(self.take(4)?, 0)).map_err(|_| place)?;
        self.take(len)
    }
}

impl Look {
    fn parse(data: &[u8]) -> Look {
        Look { font: word(data, 0), size: word(data, 2), face: word(data, 4) }
    }
}

/// The text of a paragraph, piece by piece, each with where it begins.
pub fn pieces(text: &[u8]) -> impl Iterator<Item = (usize, Piece<'_>)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let place = at;
        let rest = text.get(at..)?;
        let (piece, len) = match *rest.first()? {
            LOOK if rest.len() >= LOOK_LEN => (Piece::Look(Look::parse(&rest[1..])), LOOK_LEN),
            MERGED => (Piece::Field, 1),
            b'\t' | b' '.. => {
                let len = rest.iter().take_while(|byte| matches!(byte, b'\t' | b' '..)).count();
                (Piece::Letters(&rest[..len]), len)
            }
            _ => (Piece::Unknown, 1),
        };
        at += len;
        Some((place, piece))
    })
}

fn until_nought(data: &[u8]) -> &[u8] {
    data.split(|&byte| byte == 0).next().unwrap_or_default()
}

/// Two bytes, the high one first, or 0 if they are not there.
fn word(data: &[u8], at: usize) -> u16 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| u16::from_be_bytes(*bytes))
}

fn signed(data: &[u8], at: usize) -> i16 {
    word(data, at) as i16
}

/// The same with four bytes.
fn long(data: &[u8], at: usize) -> i32 {
    data.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |bytes| i32::from_be_bytes(*bytes))
}

/// A number of eight bytes: a sign, 8 bits for the power of two and 55 behind the point. That is as a number of four bytes has it, with
/// more behind the point, and not as others of eight bytes have it.
fn real(data: &[u8], at: usize) -> f64 {
    const BEHIND: u32 = 55;
    let bytes = data.get(at..).and_then(|rest| rest.first_chunk()).copied().unwrap_or_default();
    let bits = u64::from_be_bytes(bytes);
    let power = (bits >> BEHIND & 0xff) as i32;
    if power == 0 {
        return 0.0;
    }
    let one = 1_u64 << BEHIND;
    let value = (one | bits & (one - 1)) as f64 / one as f64 * f64::from(power - 127).exp2();
    if bits >> 63 == 1 { -value } else { value }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_with_a_point() {
        let of = |bytes: [u8; 8]| real(&bytes, 0);
        assert_eq!(of([0; 8]), 0.0);
        assert_eq!(of([0x42, 0x08, 0, 0, 0, 0, 0, 0]), 34.0);
        assert_eq!(of([0xc0, 0x80, 0, 0, 0, 0, 0, 0]), -4.0);
        assert!((of([0x42, 0x06, 0xe1, 0x47, 0xae, 0x14, 0x7a, 0xe1]) - 33.72).abs() < 1e-9);
    }

    #[test]
    fn pieces_of_a_text() {
        let text = b"a\tb\0\x02\x88\0\x18\0\x01\0c\x01\x02\0";
        let look = Look { font: 0x288, size: 24, face: 1 };
        let all = [
            (0, Piece::Letters(b"a\tb")),
            (3, Piece::Look(look)),
            (11, Piece::Letters(b"c")),
            (12, Piece::Field),
            (13, Piece::Unknown),
            (14, Piece::Unknown),
        ];
        assert_eq!(pieces(text).collect::<Vec<_>>(), all);
    }
}
