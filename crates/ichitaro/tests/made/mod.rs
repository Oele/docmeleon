//! Makes files, old and new, of what a test gives.

#![allow(dead_code)]

use docmeleon_packing::ole::Writer;

pub(crate) fn words(all: &[u16]) -> Vec<u8> {
    all.iter().flat_map(|word| word.to_le_bytes()).collect()
}

pub(crate) fn longs(all: &[u32]) -> Vec<u8> {
    all.iter().flat_map(|long| long.to_le_bytes()).collect()
}

/// Files of versions 3 to 7.
pub(crate) mod old {
    use super::{longs, words};

    /// The parts, by their numbers.
    pub(crate) const SETTINGS: u16 = 0;
    pub(crate) const TEXT: u16 = 2;
    pub(crate) const LOOKS: u16 = 3;
    pub(crate) const RUNS: u16 = 0x0f;
    pub(crate) const FRAMES: u16 = 0x10;
    pub(crate) const DRAWING: u16 = 0x17;
    pub(crate) const MACROS: u16 = 0x1d;

    /// The end of a paragraph.
    pub(crate) const END: &[u8] = b"\xfe\x41";
    /// The end of a line with rules.
    pub(crate) const ROW: &[u8] = b"\xfe\x46";

    pub(crate) fn record(tag: u16, data: &[u8]) -> Vec<u8> {
        [words(&[tag, data.len() as u16 + 4]), data.to_vec()].concat()
    }

    /// A page of 210 by 297 mm with margins of 25 mm, 80 half letters a line and 40 lines, with letters of 10.5 points.
    pub(crate) fn settings() -> Vec<u8> {
        let paper = words(&[0, 0, 11_880, 8400, 1000, 1000, 1000, 1000]);
        let grid = words(&[0, 80, 80, 0, 0, 0, 0, 40, 222, 0, 148]);
        [record(0x3061, &paper), record(0x3062, &grid)].concat()
    }

    /// A list of fonts, and which is that of the text.
    pub(crate) fn fonts(names: &[(u16, &[u8])], own: u16) -> Vec<u8> {
        let mut list = vec![0; 2];
        for (number, name) in names {
            let mut entry = words(&[0, *number]);
            entry.resize(32, 0);
            entry.extend(*name);
            entry.resize(64, 0);
            list.extend(entry);
        }
        [record(0x30a1, &list), record(0x30b1, &words(&[0, own]))].concat()
    }

    /// What stands before a line: things with their numbers.
    pub(crate) fn before(things: &[(u8, &[u8])]) -> Vec<u8> {
        let mut own = vec![0];
        for (kind, data) in things {
            own.extend([*kind, data.len() as u8]);
            own.extend(*data);
        }
        [&[0x1f][..], &(own.len() as u16 + 3).to_be_bytes(), &own].concat()
    }

    /// A field: its kind, how many half letters it takes, and what it says.
    pub(crate) fn field(kind: u8, columns: u16, data: &[u8]) -> Vec<u8> {
        [&[0x1e, kind][..], &words(&[data.len() as u16 + 6, columns]), data].concat()
    }

    /// The text that a field shows.
    pub(crate) fn shown(columns: u16, text: &[u8]) -> Vec<u8> {
        field(0x80, columns, &[&[0; 6], text].concat())
    }

    /// The looks and how far they hold, as the two parts have them.
    pub(crate) fn looks(runs: &[([u8; 4], u32)]) -> [(u16, Vec<u8>); 2] {
        let (looks, lengths): (Vec<_>, Vec<_>) = runs.iter().copied().unzip();
        [(LOOKS, looks.concat()), (RUNS, longs(&lengths))]
    }

    /// Changes the words of a part of version 3 or 4 as the program does, from a number of its own on.
    fn cover(data: &[u8], start: u16, key: u16) -> Vec<u8> {
        let mut out = Vec::new();
        for block in data.chunks(1024) {
            let mut with = u32::from(start);
            for pair in block.chunks(2) {
                out.extend(pair.iter().zip((with as u16).to_le_bytes()).map(|(byte, own)| byte ^ own));
                with <<= 1;
                if with > 0xffff {
                    with = with & 0xffff ^ u32::from(start ^ key);
                }
            }
        }
        out
    }

    /// A file of a version (1 stands for 3 and 4, 2 for 5, 3 for 6 and 7) with a title and parts. The blocks of each part stand
    /// the other way round.
    pub(crate) fn file(version: u8, title: &[u8], parts: &[(u16, Vec<u8>)]) -> Vec<u8> {
        let (start, size, room) = if version == 1 { (0x400, 1024, 0x300) } else { (0x600, 512, 0x100) };
        let number = |n: u32| if version == 3 { longs(&[n]) } else { words(&[n as u16]) };
        let mut list = Vec::new();
        let mut table = vec![u32::MAX];
        let mut blocks = Vec::new();
        for (kind, data) in parts {
            let data = match (version, *kind) {
                (1, SETTINGS) => cover(data, 0x1234, 0x89f6),
                (1, TEXT | LOOKS) => cover(data, 0x9abc, 0x45c3),
                (1, _) => data.clone(),
                _ => [longs(&[data.len() as u32]), data.clone()].concat(),
            };
            let mut entry = words(&[1, *kind, 0, 0]);
            let own: Vec<&[u8]> = data.chunks(size).collect();
            let before = table.len() as u32;
            entry.extend(number(before + own.len() as u32 - 1));
            entry.resize(if version == 3 { 16 } else { 12 }, 0);
            entry.extend(longs(&[data.len() as u32]));
            entry.resize(64, 0);
            list.extend(entry);
            for (at, block) in own.iter().rev().enumerate() {
                table.push(if at == 0 { u32::MAX } else { before + at as u32 - 1 });
                let mut block = block.to_vec();
                block.resize(size, 0);
                blocks.extend(block);
            }
        }
        list.resize(size, 0);
        // One piece of the table is enough for these.
        let mut heads = vec![0, table.len() as u32 - 1, u32::MAX, 0, 0, 0, 0, 0];
        heads.append(&mut table);
        let table: Vec<u8> = heads.into_iter().flat_map(number).collect();
        assert!(table.len() <= room, "too long for a test");
        let mut out = b"DOC\0\0\0\0\0".to_vec();
        out.resize(0x12, 0);
        out.extend([version, 0]);
        out.resize(0x40, 0);
        out.extend(title);
        out.resize(0x100, 0);
        out.extend(table);
        out.resize(start, 0xff);
        [out, list, blocks].concat()
    }

    /// A file of version 5 with this text and nothing special.
    pub(crate) fn plain(text: &[u8]) -> Vec<u8> {
        file(2, b"", &[(SETTINGS, settings()), (TEXT, text.to_vec())])
    }
}

/// Files of version 8 and later.
pub(crate) mod new {
    use super::{Writer, longs, words};

    /// What changes of the looks: how many units later, and the numbers of the things with what they say.
    pub(crate) type Change<'a> = (u32, &'a [(u8, &'a [u8])]);

    fn high(all: &[u16]) -> Vec<u8> {
        all.iter().flat_map(|word| word.to_be_bytes()).collect()
    }

    fn high_long(n: usize) -> [u8; 4] {
        (n as u32).to_be_bytes()
    }

    pub(crate) fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// A mark: its kind, what it says, and whether text follows it.
    pub(crate) fn mark(kind: u16, data: &[u16], has_text: bool) -> Vec<u16> {
        let end = if has_text { 0x1d } else { 0x1f };
        [&[0x1c, kind, data.len() as u16 + 4], data, &[end]].concat()
    }

    /// The end of the text that follows a mark.
    pub(crate) const UNTIL: [u16; 5] = [0x1e, 5, 0, 1, 0x1f];

    /// What stands before a paragraph.
    pub(crate) fn before(things: &[(u16, &[u16])]) -> Vec<u16> {
        let mut own = vec![0];
        for (kind, data) in things {
            own.extend([*kind, data.len() as u16]);
            own.extend(*data);
        }
        own.push(0xffff);
        mark(0x10, &own, false)
    }

    /// A field with its parts: the number of each, and the text of it.
    pub(crate) fn field(kind: u16, parts: &[(u16, &str)]) -> Vec<u16> {
        let mut out = mark(0, &[0, kind, 0, 0], false);
        for (number, text) in parts {
            out.extend(mark(1, &[0, *number, 1], true));
            out.extend(units(text));
            out.extend(UNTIL);
        }
        out
    }

    /// A text, and where its looks change: after how many units, and what is said of it.
    pub(crate) fn text(units: &[u16], changes: &[Change<'_>]) -> Vec<u8> {
        let mut out = [&b"TextV.01"[..], &high_long(units.len()), &high(units)].concat();
        for (count, things) in changes {
            if *count > 0 {
                out.push(0);
                out.extend(count.to_be_bytes());
            }
            out.push(0xfe);
            for (number, data) in *things {
                out.extend([*number, data.len() as u8]);
                out.extend(*data);
            }
            out.extend([0xff, 0]);
        }
        out
    }

    /// A stream of texts. The blocks of each stand the other way round.
    pub(crate) fn blocks(texts: &[(u32, Vec<u8>)]) -> Vec<u8> {
        const SIZE: usize = 64;
        let (mut body, mut list, mut count) = (Vec::new(), Vec::new(), 0);
        for (number, data) in texts {
            let own: Vec<&[u8]> = data.chunks(SIZE).collect();
            list.extend(number.to_be_bytes());
            for n in [0, data.len(), own.len(), own.len()] {
                list.extend(high_long(n));
            }
            for at in 0..own.len() {
                list.extend(high_long(count + own.len() - 1 - at));
            }
            for block in own.iter().rev() {
                body.extend(*block);
                body.resize(body.len().next_multiple_of(SIZE), 0);
            }
            count += own.len();
        }
        let head = [&b"SsmgV.01"[..], &high_long(texts.len()), &high_long(SIZE), &high_long(count)].concat();
        [head, body, list].concat()
    }

    /// The page: 210 by 297 mm, margins of 25 mm, 80 half letters a line, letters of 10.5 points and lines of 5.55 mm.
    pub(crate) fn styles() -> Vec<u8> {
        let thing = |tag: u16, data: &[u8]| [high(&[tag, data.len() as u16]), data.to_vec()].concat();
        let paper = [&[0b110][..], &high_long(21_000), &high_long(29_700)].concat();
        let margins = [&[0, 0b111_1000][..], &high(&[2500; 4])].concat();
        let letters = [&[0b11][..], &high(&[7, 370])].concat();
        let grid = [&[0b1000_0010][..], &high(&[185, 80])].concat();
        let own =
            [thing(0x1001, &paper), thing(0x1002, &margins), thing(0x1006, &letters), thing(0x100b, &grid)];
        let own = own.concat();
        [&high(&[1, 1, 0x1000])[..], &high_long(own.len()), &own].concat()
    }

    /// The fonts: the number, the name, how heavy it is and whether it is slanted.
    pub(crate) fn fonts(all: &[(u16, &str, u32, bool)]) -> Vec<u8> {
        let mut out = [&b"FontV.01"[..], &high(&[all.len() as u16])].concat();
        for (number, name, weight, is_italic) in all {
            out.extend(high(&[*number]));
            out.extend([0; 16]);
            out.extend(weight.to_be_bytes());
            out.extend([u8::from(*is_italic), 0, 0, 0, 0, 0, 0, 0]);
            for text in [*name, "Regular"] {
                out.extend(high(&units(text)));
                out.extend([0, 0]);
                if text == *name {
                    out.extend([0; 12]);
                }
            }
        }
        out
    }

    /// A picture as it stands in a stream of its own.
    pub(crate) fn picture(name: &[u8], data: &[u8]) -> Vec<u8> {
        [&[0; 16][..], &[name.len() as u8], name, &[0; 25], data].concat()
    }

    /// The list of what is embedded: the number of each and the size that it is shown in.
    pub(crate) fn sizes(all: &[(u32, [u32; 2])]) -> Vec<u8> {
        let mut out = longs(&[all.len() as u32, 0, 0, 0]);
        for (number, size) in all {
            out.extend([1, 0, 0]);
            out.extend(longs(&[2, *number]));
            out.extend([0, 0]);
            out.extend(longs(&[5000, 5000, 25, 0, 1, u32::MAX, 1]));
            out.extend(longs(&[4]));
            out.extend(b"name");
            out.extend(longs(&[1]));
            out.extend(longs(size));
        }
        out
    }

    /// The title, the subject and so on, by their numbers.
    pub(crate) fn info(all: &[(u32, &[u8])]) -> Vec<u8> {
        let (mut list, mut texts) = (Vec::new(), Vec::new());
        for (number, text) in all {
            let at = 8 + 8 * all.len() + texts.len();
            list.extend(longs(&[*number, at as u32]));
            texts.extend(longs(&[30, text.len() as u32 + 1]));
            texts.extend([*text, &[0]].concat());
            texts.resize(texts.len().next_multiple_of(4), 0);
        }
        let section =
            [longs(&[(8 + list.len() + texts.len()) as u32, all.len() as u32]), list, texts].concat();
        let kind: [u8; 16] =
            [0xe0, 0x85, 0x9f, 0xf2, 0xf9, 0x4f, 0x68, 0x10, 0xab, 0x91, 0x08, 0x00, 0x2b, 0x27, 0xb3, 0xd9];
        let head = [words(&[0xfffe, 0, 4, 2]), vec![0; 16], longs(&[1])].concat();
        [head, kind.to_vec(), longs(&[48]), section].concat()
    }

    /// A file with these streams, and with the page.
    pub(crate) fn file(streams: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut out = Writer::new([0; 16]);
        if streams.iter().all(|(name, _)| *name != "DocumentViewStyles") {
            out.add("DocumentViewStyles", styles());
        }
        for (name, data) in streams {
            out.add(name, data.clone());
        }
        out.finish().unwrap()
    }

    /// A file with this text and nothing special.
    pub(crate) fn plain(own: &[u16]) -> Vec<u8> {
        file(&[("DocumentText", blocks(&[(0, text(own, &[]))]))])
    }
}
