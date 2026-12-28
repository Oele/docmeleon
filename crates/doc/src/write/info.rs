//! The title, the author and the like: a set of properties by numbers ([MS-OLEPS] 2.21 and 2.25.1).

use docmeleon_packing::charset;
use docmeleon_text::Info;

/// What the set is: that of the summary of a document.
const SUMMARY: [u8; 16] =
    [0xe0, 0x85, 0x9f, 0xf2, 0xf9, 0x4f, 0x68, 0x10, 0xab, 0x91, 0x08, 0x00, 0x2b, 0x27, 0xb3, 0xd9];

/// The stream with what a document says of itself.
pub(super) fn stream(info: &Info) -> Vec<u8> {
    let all = [
        (2_u32, &info.title),
        (3, &info.subject),
        (4, &info.author),
        (5, &info.keywords),
        (6, &info.comment),
    ];
    let texts: Vec<(u32, &str)> =
        all.into_iter().filter_map(|(number, text)| Some((number, text.as_deref()?))).collect();
    // As Windows in the West has letters, or else in UTF-8.
    let west = |text: &str| text.chars().map(charset::windows_west).collect::<Option<Vec<u8>>>();
    let is_west = texts.iter().all(|(_, text)| west(text).is_some());
    let page: u16 = if is_west { 1252 } else { 65_001 };

    let mut values = vec![(1_u32, [2, 0, 0, 0, page.to_le_bytes()[0], page.to_le_bytes()[1], 0, 0].to_vec())];
    for (number, text) in texts {
        let mut text = west(text).filter(|_| is_west).unwrap_or_else(|| text.as_bytes().to_vec());
        text.push(0);
        let mut value = 30_u32.to_le_bytes().to_vec();
        value.extend((text.len() as u32).to_le_bytes());
        value.extend(text);
        value.resize(value.len().next_multiple_of(4), 0);
        values.push((number, value));
    }
    let mut set = vec![0; 4];
    set.extend((values.len() as u32).to_le_bytes());
    let mut at = 8 + 8 * values.len();
    for (number, value) in &values {
        set.extend(number.to_le_bytes());
        set.extend((at as u32).to_le_bytes());
        at += value.len();
    }
    values.into_iter().for_each(|(_, value)| set.extend(value));
    let len = (set.len() as u32).to_le_bytes();
    set[..4].copy_from_slice(&len);

    // Which form it has, the system that made it, and where the one set starts.
    let mut out = vec![0xfe, 0xff, 0, 0, 5, 0, 2, 0];
    out.extend([0; 16]);
    out.extend(1_u32.to_le_bytes());
    out.extend(SUMMARY);
    out.extend(48_u32.to_le_bytes());
    out.extend(set);
    out
}
