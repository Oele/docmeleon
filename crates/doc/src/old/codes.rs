//! The changes of Word 6 and 95, whose codes have one byte, as those of Word 97.
//!
//! The codes come in the order of Word 97's, a fixed number higher for each kind: [MS-DOC] still has them in the short form of a
//! change (2.9.215). Where an operand was shorter, it is made as Word 97 has it.

use crate::bytes::word;
use crate::prl::OLD_NUMBER;

/// What the operand of a code is like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// None. Word 97 has a byte there, which says nothing.
    Bare,
    /// So many bytes, which are the same in Word 97.
    Same(u8),
    /// Its length stands before it, in one byte.
    Long,
    /// The same in Word 97, where it always has so many bytes.
    Sized(u8),
    /// Tab stops, which can say that their length is to be counted.
    Tabs,
    /// A line, in two bytes.
    Line,
    /// Six lines.
    Lines,
    /// The cells of a row, with a length of two bytes.
    Cells,
    /// Lines of some cells.
    LinesOfCells,
    /// A sign: its font, and its code in one byte.
    Sign,
    /// A font for all text, of which later files have three.
    Font,
}

use Form::{Bare, Cells, Font, Line, Lines, LinesOfCells, Long, Same, Sign, Sized, Tabs};

/// The code for text in another character set than that of the file: whether it is in one, and the number of that.
pub(super) const CHARSET: u16 = 0xea08;
/// The code of Word 97 that says nothing here. What has it is only passed over.
const NOTHING: u16 = 0;

/// The code of Word 97 for one of these, and what its operand is like; none if it is not known.
fn known(code: u8) -> Option<(u16, Form)> {
    Some(match code {
        // Paragraphs.
        0x02 => (0x4600, Same(2)),
        0x03 | 0x34 => (NOTHING, Long),
        0x04 => (0x2602, Same(1)),
        0x05 => (0x2403, Same(1)),
        0x06..=0x0b => (0x2404 + u16::from(code - 0x06), Same(1)),
        0x0c => (OLD_NUMBER, Long),
        0x0d => (0x260a, Same(1)),
        0x0e => (0x240c, Same(1)),
        0x0f => (0xc60d, Long),
        0x10 | 0x11 => (0x840e + u16::from(code - 0x10), Same(2)),
        0x12 => (0x4610, Same(2)),
        0x13 => (0x8411, Same(2)),
        0x14 => (0x6412, Same(4)),
        0x15 | 0x16 => (0xa413 + u16::from(code - 0x15), Same(2)),
        0x17 => (0xc615, Tabs),
        0x18 | 0x19 => (0x2416 + u16::from(code - 0x18), Same(1)),
        0x1a..=0x1c => (0x8418 + u16::from(code - 0x1a), Same(2)),
        0x1d => (0x261b, Same(1)),
        0x1e..=0x24 => (NOTHING, Same(2)),
        0x25 => (0x2423, Same(1)),
        0x26..=0x2b => (0x6424 + u16::from(code - 0x26), Line),
        0x2c => (0x242a, Same(1)),
        0x2d..=0x2f => (0x442b + u16::from(code - 0x2d), Same(2)),
        0x30 | 0x31 => (0x842e + u16::from(code - 0x30), Same(2)),
        0x32 | 0x33 => (0x2430 + u16::from(code - 0x32), Same(1)),
        0x35..=0x3a => (0x2433 + u16::from(code - 0x35), Same(1)),
        // Characters.
        0x41..=0x43 => (0x0800 + u16::from(code - 0x41), Same(1)),
        0x44 => (0x6a03, Sized(4)),
        0x45 => (NOTHING, Same(2)),
        0x46 => (NOTHING, Same(4)),
        0x47 => (0x0806, Same(1)),
        0x48 => (NOTHING, Same(2)),
        // The character set, if it is not that of the file.
        0x49 => (CHARSET, Same(3)),
        0x4a => (0x6a09, Sign),
        0x4b => (0x080a, Same(1)),
        0x4c => (NOTHING, Same(2)),
        0x4d => (0x2a0c, Same(1)),
        0x4f => (NOTHING, Long),
        0x50 => (0x4a30, Same(2)),
        0x51 | 0x52 => (NOTHING, Long),
        0x53 => (0x2a33, Bare),
        0x54 => (NOTHING, Same(1)),
        0x55..=0x5c => (0x0835 + u16::from(code - 0x55), Same(1)),
        0x5d => (0x4a4f, Font),
        0x5e => (0x2a3e, Same(1)),
        0x5f => (NOTHING, Same(3)),
        0x60 => (0x8840, Same(2)),
        0x61 => (0x486d, Same(2)),
        0x62 => (0x2a42, Same(1)),
        0x63 => (0x4a43, Same(2)),
        0x64 | 0x66 => (NOTHING, Same(1)),
        0x65 => (0x4845, Same(2)),
        0x67 | 0x69 | 0x6a | 0x6c => (NOTHING, Long),
        0x68 => (0x2a48, Same(1)),
        0x6b => (0x484b, Same(2)),
        0x6d | 0x6e | 0x71 => (NOTHING, Same(2)),
        0x6f | 0x70 => (0x4a4f + u16::from(code - 0x6f), Same(2)),
        0x73 => (0x2a53, Same(1)),
        0x74..=0x76 => (0x0854 + u16::from(code - 0x74), Same(1)),
        // Pictures.
        0x77 => (NOTHING, Same(1)),
        0x78 => (NOTHING, Long),
        0x79..=0x7c => (NOTHING, Same(2)),
        // Sections.
        0x83 | 0x84 => (0x3000 + u16::from(code - 0x83), Same(1)),
        0x85 => (0xd202, Long),
        0x88 | 0x89 => (0xf203 + u16::from(code - 0x88), Same(3)),
        0x8a | 0x8b => (0x3005 + u16::from(code - 0x8a), Same(1)),
        0x8c | 0x8d => (0x5007 + u16::from(code - 0x8c), Same(2)),
        0x8e | 0x8f => (0x3009 + u16::from(code - 0x8e), Same(1)),
        0x90 => (0x500b, Same(2)),
        0x91 => (0x900c, Same(2)),
        0x92 | 0x93 => (0x300d + u16::from(code - 0x92), Same(1)),
        0x94 | 0x95 => (0xb00f + u16::from(code - 0x94), Same(2)),
        0x96..=0x99 => (0x3011 + u16::from(code - 0x96), Same(1)),
        0x9a => (0x5015, Same(2)),
        0x9b => (0x9016, Same(2)),
        0x9c | 0x9d => (0xb017 + u16::from(code - 0x9c), Same(2)),
        0x9e | 0x9f => (0x3019 + u16::from(code - 0x9e), Same(1)),
        0xa0 | 0xa1 => (0x501b + u16::from(code - 0xa0), Same(2)),
        0xa2 => (0x301d, Same(1)),
        0xa3 => (NOTHING, Same(3)),
        0xa4..=0xa7 => (0xb01f + u16::from(code - 0xa4), Same(2)),
        0xa8 | 0xa9 => (0x9023 + u16::from(code - 0xa8), Same(2)),
        0xaa => (0xb025, Same(2)),
        0xab => (0x5026, Same(2)),
        // Rows of tables.
        0xb6 => (0x5400, Same(2)),
        0xb7 | 0xb8 => (0x9601 + u16::from(code - 0xb7), Same(2)),
        0xb9 | 0xba => (0x3403 + u16::from(code - 0xb9), Same(1)),
        0xbb => (0xd605, Lines),
        0xbd => (0x9407, Same(2)),
        0xbe => (0xd608, Cells),
        0xbf => (0xd609, Long),
        0xc0 => (0x740a, Same(4)),
        0xc1 => (0xd620, LinesOfCells),
        0xc2 => (0x7621, Same(4)),
        0xc3 => (0x5622, Same(2)),
        0xc4 => (0x7623, Same(4)),
        0xc5 | 0xc6 => (0x5624 + u16::from(code - 0xc5), Same(2)),
        0xc7 => (NOTHING, Same(5)),
        0xc8 => (0x7627, Same(4)),
        _ => return None,
    })
}

/// The same for files in Hebrew and Arabic, which have codes of their own for text from right to left. Each has its length before it.
/// They are known by those of other text that stand beside them in the same styles.
fn known_from_right(code: u8) -> Option<(u16, Form)> {
    Some(match code {
        0x40 => (0x2441, Sized(1)),
        0x4f => (0x085a, Sized(1)),
        0x6f | 0x70 => (0x085c + u16::from(code - 0x6f), Sized(1)),
        0x71 => (0x4a5e, Sized(2)),
        0x72 => (0x485f, Sized(2)),
        0x73 | 0x74 => (0x4a60 + u16::from(code - 0x73), Sized(2)),
        0xb3..=0xb5 => (0x3228 + u16::from(code - 0xb3), Sized(1)),
        _ => return known(code),
    })
}

/// A line in two bytes, as one in four: how wide, which kind, its colour, and the room to the text.
pub(super) fn line(bits: u16) -> [u8; 4] {
    // All ones say nothing of it.
    if bits == u16::MAX {
        return [0xff; 4];
    }
    let (width, kind) = (bits & 7, bits >> 3 & 3);
    let (kind, eighths) = match (kind, width) {
        (0, _) => return [0; 4],
        (_, 6) => (6, 6),
        (_, 7) => (7, 6),
        // A thick one is twice as wide.
        (2, width) => (1, 12 * width),
        (3, width) => (3, 6 * width),
        (_, width) => (1, 6 * width),
    };
    let color = bits >> 6 & 31;
    [eighths.max(2) as u8, kind, color as u8, (bits >> 11) as u8 | (bits as u8 & 0x20)]
}

/// Puts a code of Word 97 and its operand behind others.
pub(super) fn put(code: u16, operand: &[u8], out: &mut Vec<u8>) {
    out.extend(code.to_le_bytes());
    match code {
        0xd608 => out.extend((operand.len() as u16 + 1).to_le_bytes()),
        _ if code >> 13 == 6 => out.push(operand.len().min(255) as u8),
        _ => {}
    }
    out.extend(operand);
}

/// Puts a row of changes behind others, as Word 97 has them. Whether all of it is known.
pub(super) fn translate(bytes: &[u8], is_from_right_to_left: bool, out: &mut Vec<u8>) -> bool {
    let mut rest = bytes;
    while let [code, after @ ..] = rest {
        // A row can have a zero behind it, so that its length is even.
        if *code == 0 {
            return rest.iter().all(|&byte| byte == 0);
        }
        let of = if is_from_right_to_left { known_from_right(*code) } else { known(*code) };
        let Some((new, form)) = of else { return false };
        let (from, len) = match form {
            Bare => (0, 0),
            Same(len) => (0, usize::from(len)),
            Line | Font => (0, 2),
            Lines => (0, 12),
            LinesOfCells => (0, 5),
            Cells => {
                let Some(len) = word(after, 0) else { return false };
                (2, usize::from(len).saturating_sub(1))
            }
            Long | Sized(_) | Sign | Tabs => match after {
                [255, gone, ..] if form == Tabs => {
                    let gone = usize::from(*gone);
                    let Some(new) = after.get(2 + 4 * gone) else { return false };
                    (1, 2 + 4 * gone + 3 * usize::from(*new))
                }
                [len, ..] => (1, usize::from(*len)),
                [] => return false,
            },
        };
        let Some(operand) = after.get(from..from + len) else { return false };
        rest = &after[from + len..];
        put_new(new, form, operand, out);
    }
    true
}

fn put_new(new: u16, form: Form, operand: &[u8], out: &mut Vec<u8>) {
    let line_at = |at: usize| line(word(operand, at).unwrap_or(0));
    match form {
        _ if new == NOTHING => {}
        Bare => put(new, &[0], out),
        Same(_) | Long => put(new, operand, out),
        Sized(len) => {
            let mut all = operand.to_vec();
            all.resize(len.into(), 0);
            put(new, &all, out);
        }
        // One that is too long for its length says that it is to be counted.
        Tabs => {
            out.extend(new.to_le_bytes());
            out.push(operand.len().min(255) as u8);
            out.extend(operand);
        }
        Font => (new..new + 3).for_each(|code| put(code, operand, out)),
        Line => put(new, &line_at(0), out),
        Lines => {
            let lines: Vec<u8> = (0..6).flat_map(|k| line_at(2 * k)).collect();
            put(new, &lines, out);
        }
        LinesOfCells => {
            let mut all = operand[..3].to_vec();
            all.extend(line_at(3));
            put(new, &all, out);
        }
        Sign => {
            let mut all = operand.get(..2).unwrap_or(&[0, 0]).to_vec();
            all.extend([operand.get(2).copied().unwrap_or(0), 0xf0]);
            put(new, &all, out);
        }
        Cells => {
            let count = usize::from(operand.first().copied().unwrap_or(0));
            let edges = (1 + 2 * (count + 1)).min(operand.len());
            let mut all = operand[..edges].to_vec();
            // The end of the last one can be missing where it is zero.
            for cell in operand[edges..].chunks(10).take(count) {
                let mut own = [0; 10];
                own[..cell.len()].copy_from_slice(cell);
                all.extend([own[0] & 3, 0, 0, 0]);
                all.extend((0..4).flat_map(|k| line(word(&own, 2 + 2 * k).unwrap_or(0))));
            }
            put(new, &all, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prl::prls;

    fn new(old: &[u8]) -> Vec<(u16, Vec<u8>)> {
        let mut out = Vec::new();
        assert!(translate(old, false, &mut out), "{old:x?}");
        prls(&out).map(|prl| (prl.code, prl.operand.to_vec())).collect()
    }

    #[test]
    fn codes_and_their_operands() {
        // In the middle, bold, 14 points, a tab stop, and a zero that says nothing.
        let old = [0x05, 1, 0x55, 1, 0x63, 28, 0, 0x0f, 5, 0, 1, 0x68, 1, 2, 0];
        let expected =
            [(0x2403, vec![1]), (0x0835, vec![1]), (0x4a43, vec![28, 0]), (0xc60d, vec![0, 1, 0x68, 1, 2])];
        assert_eq!(new(&old), expected);
        assert_eq!(new(&[0x44, 4, 1, 2, 3, 0]), [(0x6a03, vec![1, 2, 3, 0])]);
        // As plain as its style, which has nothing behind it, and italic.
        assert_eq!(new(&[0x53, 0x56, 1]), [(0x2a33, vec![0]), (0x0836, vec![1])]);
        assert_eq!(new(&[0x4a, 3, 1, 0, 0xd4]), [(0x6a09, vec![1, 0, 0xd4, 0xf0])]);
        assert_eq!(new(&[0x17, 255, 1, 5, 0, 9, 0, 1, 7, 0, 2]), [(0xc615, vec![1, 5, 0, 9, 0, 1, 7, 0, 2])]);
    }

    #[test]
    fn lines_get_two_bytes_more() {
        // Three quarters of a point, one point from the text; the double one is twice as wide, and red.
        assert_eq!(new(&[0x26, 0x09, 0x08]), [(0x6424, vec![6, 1, 0, 1])]);
        assert_eq!(new(&[0x29, 0x9a, 0x01]), [(0x6427, vec![12, 3, 6, 0])]);
        assert_eq!(new(&[0x26, 0, 0]), [(0x6424, vec![0; 4])]);
        let lines = new(&[&[0xbb][..], &[9, 0].repeat(6)].concat());
        assert_eq!(lines, [(0xd605, [6, 1, 0, 0].repeat(6))]);
    }

    #[test]
    fn cells_get_ten_bytes_more() {
        let old =
            [&[0xbe, 28, 0, 2, 0, 0, 100, 0, 200, 0][..], &[1, 0, 9, 0, 0, 0, 0, 0, 0, 0], &[2, 0], &[0; 9]];
        let old = old.concat();
        let [(code, cells)] = &new(&old)[..] else { panic!() };
        assert_eq!((*code, cells.len()), (0xd608, 7 + 2 * 20));
        assert_eq!((&cells[7..15], cells[27]), (&[1, 0, 0, 0, 6, 1, 0, 0][..], 2));
    }

    #[test]
    fn what_is_not_known_ends_it() {
        let mut out = Vec::new();
        assert!(!translate(&[0x55, 1, 0xf0, 7], false, &mut out));
        assert_eq!(out, [0x35, 0x08, 1]);
        for cut in [&[0x63, 1][..], &[0x0f], &[0x0f, 9, 1], &[0xbe, 1], &[0x17, 255], &[0x17, 255, 200, 0]] {
            assert!(!translate(cut, false, &mut out), "{cut:x?}");
        }
        // The same code says something else in files that are written from right to left.
        out.clear();
        assert!(translate(&[0x71, 2, 3, 0, 0x55, 1], true, &mut out));
        assert_eq!(out, [0x5e, 0x4a, 3, 0, 0x35, 0x08, 1]);
    }
}
