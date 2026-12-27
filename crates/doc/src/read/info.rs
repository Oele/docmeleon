//! The title, the author and the like: a set of properties by numbers ([MS-OLEPS] 2.21 and 2.25.1).

use docmeleon_packing::charset;
use docmeleon_text::Info;

use crate::bytes::{long, part, wide, word};

/// Text in UTF-16 has this for its character set.
const UNICODE: u16 = 1200;

/// Reads what a document says of itself.
pub(super) fn read(stream: &[u8]) -> Info {
    let mut info = Info::default();
    let Some(at) = long(stream, 44).map(|at| at as usize) else { return info };
    let set = stream.get(at..).unwrap_or_default();
    let count = (long(set, 4).unwrap_or(0) as usize).min(set.len() / 8);
    let property = |wanted: u32| {
        let at = (0..count).find(|k| long(set, 8 + 8 * k) == Some(wanted))?;
        set.get(long(set, 12 + 8 * at)? as usize..)
    };
    let page = property(1).and_then(|value| word(value, 4)).unwrap_or(1252);
    let text = |wanted: u32| {
        let value = property(wanted)?;
        let len = long(value, 4)? as usize;
        let text = match long(value, 0)? {
            30 if page == UNICODE => wide(value, 8, len / 2),
            30 if page == 65_001 => String::from_utf8_lossy(part(value, 8, len)).into_owned(),
            30 => {
                let page = if charset::is_known(page) { page } else { 1252 };
                charset::decode(page, part(value, 8, len)).into_owned()
            }
            31 => wide(value, 8, len),
            _ => return None,
        };
        let text = text.split('\0').next().unwrap_or_default().to_owned();
        Some(text).filter(|text| !text.is_empty())
    };
    info.title = text(2);
    info.subject = text(3);
    info.author = text(4);
    info.keywords = text(5);
    info.comment = text(6);
    info
}
