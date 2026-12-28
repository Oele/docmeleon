//! What is a file of WordPerfect 4.

use std::borrow::Cow;

use docmeleon_core::Error;

use super::codes::{Code, codes};

/// A file. All of it is a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// What a file may be filled up with at its end.
const FILL: [u8; 2] = [0, 0x1a];

/// Whether the bytes may be a document of WordPerfect 4: they have codes of it, and nothing that it does not have. A plain text, without
/// any code, is none.
pub fn is_wordperfect(data: &[u8]) -> bool {
    let data = without_fill(data);
    if std::str::from_utf8(data).is_ok() {
        // A plain text, of ASCII or of today.
        return false;
    }
    // How many longer codes there are, starts of bold and underlined text less their ends, ends of lines, and those
    // that DOS has.
    let (mut long, mut lines, mut lines_of_dos) = (0, 0, 0);
    let (mut pairs, mut open) = (0, [0i64; 2]);
    let mut was_return = false;
    for (_, code) in codes(data) {
        let is_return = code == Code::Single(b'\r');
        match code {
            Code::Stray(_) => return false,
            Code::Long(code, data) if !is_sound(code, data) => return false,
            Code::Long(..) => long += 1,
            Code::Single(byte @ (0x9c | 0x9d | 0x94 | 0x95)) => {
                pairs += 1;
                open[usize::from(byte < 0x9c)] += if matches!(byte, 0x9d | 0x94) { 1 } else { -1 };
            }
            Code::Single(b'\n' | b'\r') => {
                lines += 1;
                lines_of_dos += usize::from(was_return && code == Code::Single(b'\n'));
            }
            Code::Letters(_) | Code::Single(_) => {}
        }
        was_return = is_return;
    }
    let has_codes = long > 0 || pairs > 0 && open.iter().all(|open| open.abs() <= 1);
    has_codes && 10 * lines_of_dos <= lines
}

/// Whether what is in a longer code can be in it, for those that go on up to the next byte like their first one. In a text of Windows or
/// the Macintosh two letters with accents may look like such a code.
fn is_sound(code: u8, data: &[u8]) -> bool {
    let has = |byte: u8| data.contains(&byte);
    match code {
        0xd1 => data.get(2..4) == Some(&[0xff, 0xff]),
        0xd2 | 0xd7 | 0xe2 => has(0xff),
        0xdc => matches!(data.len(), 7 | 30 | 31),
        0xdf => !has(b'\n') && !has(b'\r'),
        0xe9 => data.len() >= 6 && data[0] >> 4 < 4,
        0xea | 0xed => has(0),
        0xf2 => data.get(3) == Some(&0),
        _ => true,
    }
}

fn without_fill(data: &[u8]) -> &[u8] {
    let len = data.iter().rposition(|byte| !FILL.contains(byte)).map_or(0, |at| at + 1);
    &data[..len]
}

impl<'a> File<'a> {
    /// Takes a file, if it may be one of WordPerfect 4.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_wordperfect(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The text, without what fills up the end of the file.
    pub fn text(&self) -> &[u8] {
        without_fill(&self.data)
    }
}
