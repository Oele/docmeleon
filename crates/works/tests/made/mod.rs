//! Files made by hand, byte by byte, after what is known of the format.
#![allow(dead_code, reason = "each test uses what it needs")]

pub(crate) mod later;
pub(crate) mod little;
pub(crate) mod pc;
pub(crate) mod storage;

use docmeleon_packing::ole::Writer;

pub(crate) fn words(words: &[i32]) -> Vec<u8> {
    words.iter().flat_map(|&word| (word as u16).to_be_bytes()).collect()
}

pub(crate) fn long(n: usize) -> [u8; 4] {
    (n as u32).to_be_bytes()
}

/// A head: the number of the version, that of the program, and in version 3 whether there are a header and a footer.
pub(crate) fn head(version: u32, kind: u16, bands: u8) -> Vec<u8> {
    let mut out = version.to_be_bytes().to_vec();
    out.extend(words(&[40, 3, 330, 508, 0, 0, kind.into(), 0]));
    out.resize(32, 0);
    out[24] = bands;
    out
}

/// A record: its kind, its two height bytes and its data.
pub(crate) fn record(kind: u8, heights: [u8; 2], data: &[u8]) -> Vec<u8> {
    let mut out = vec![kind, 0, heights[0], heights[1]];
    out.extend((data.len() as u16).to_be_bytes());
    out.extend(data);
    out
}

/// A line of 12 points that ends its paragraph.
pub(crate) fn line(text: &[u8]) -> Vec<u8> {
    record(0x20, [4, 12], text)
}

/// Alignment, spacing, right edge, left indent, first line and tabs.
pub(crate) fn ruler(alignment: u8, spacing: u8, [right, left, first]: [i32; 3], tabs: &[i32]) -> Vec<u8> {
    let mut data = vec![alignment, spacing];
    data.resize(10, 0);
    data.extend(words(&[right, left, first]));
    data.extend(words(tabs));
    record(0x80, [4, 0], &data)
}

/// The print record of paper of 8.5 by 11 inches.
pub(crate) fn print_record() -> Vec<u8> {
    let mut out = words(&[3, 0, 72, 72, 0, 0, 730, 552, -31, -30, 761, 582]);
    out.resize(120, 0);
    out
}

/// The settings of versions 1 and 2: margins at the left, the top, the right and the bottom, header, footer, and the look of
/// what says none.
pub(crate) fn settings(
    margins: [i32; 4],
    header: &[u8],
    footer: &[u8],
    [font, size, style]: [u8; 3],
) -> Vec<u8> {
    let mut data = print_record();
    data.extend(words(&margins));
    for (at, band) in [(130, header), (230, footer)] {
        data.resize(at, 0);
        data.push(band.len() as u8);
        data.extend(band);
    }
    data.resize(330, 0);
    data.extend([0, font, 0, size, 0, style]);
    data.resize(350, 0);
    record(2, [0; 2], &data)
}

/// A picture of version 1 or 2 beside a line, with its frame.
pub(crate) fn picture(line: i32, frame: [i32; 4]) -> Vec<u8> {
    let data = [words(&[0, 0, line, 0]), words(&frame), pict()].concat();
    record(1, [0; 2], &data)
}

/// The start of a picture: its length, its frame, and what says that it is of version 1.
pub(crate) fn pict() -> Vec<u8> {
    [words(&[13, 0, 0, 40, 60]), vec![0x11, 1, 0xff]].concat()
}

/// The head of something drawn in version 2 or a later one: its number, its page, where it is counted from, its frame.
pub(crate) fn drawn(
    is_old: bool,
    kind: i32,
    page: i32,
    [down, across]: [usize; 2],
    frame: [i32; 4],
) -> Vec<u8> {
    let mut out = words(&[kind, page]);
    out.resize(if is_old { 12 } else { 26 }, 0);
    out.extend(long(down));
    out.extend(long(across));
    out.extend(frame.iter().flat_map(|n| (n << 16).to_be_bytes()));
    out.resize(if is_old { 39 } else { 57 }, 0);
    out
}

/// What a box with text has after its head. The styles are font, face and size; each run is a start and a style.
pub(crate) fn boxed(
    is_old: bool,
    alignment: i32,
    text: &[u8],
    styles: &[[i32; 3]],
    runs: &[[i32; 2]],
) -> Vec<u8> {
    let mut out = words(&[alignment]);
    out.resize(if is_old { 6 } else { 22 }, 0);
    let mut table = words(&[runs.len() as i32, styles.len() as i32]);
    table.resize(20, 0);
    runs.iter().for_each(|run| table.extend(words(run)));
    table.extend(words(&[text.len() as i32 + 1, -1]));
    let mut list = Vec::new();
    for [font, face, size] in styles {
        list.extend(words(&[1, 12, 9, *font, face << 8, *size, 0xffff, 0, 0]));
    }
    for block in [&table[..], &list, &[], &[0; 8], &[], text] {
        out.extend(long(block.len()));
        out.extend(block);
    }
    out
}

/// A list of what is drawn, as the data of a record or a chunk.
pub(crate) fn list(is_old: bool, things: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0; if is_old { 0x14e } else { 0x162 }];
    out.extend(words(&[things.len() as i32]));
    out.extend(things.concat());
    out
}

/// The record of version 3 for a list.
pub(crate) fn list_record(data: &[u8]) -> Vec<u8> {
    [&[3, 0][..], &long(data.len()), data].concat()
}

/// A header or a footer of version 3.
pub(crate) fn band(records: &[Vec<u8>]) -> Vec<u8> {
    let mut data = long(records.len()).to_vec();
    data.extend(words(&[0, 0, 20, 500]));
    data.push(0);
    data.extend(records.concat());
    [&long(data.len())[..], &data].concat()
}

/// A name of version 2 or 3 in its room.
pub(crate) fn name(name: &[u8], room: usize) -> Vec<u8> {
    let mut out = vec![name.len() as u8];
    out.extend(name);
    out.resize(room, 0);
    out
}

/// A stream of version 4 with these chunks. The first is the text and has no name of its own.
pub(crate) fn chunks(text: &[u8], others: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let all: Vec<(&[u8; 4], &[u8])> = std::iter::once((b"TEXT", text))
        .chain(others.iter().map(|(name, data)| (*name, &data[..])))
        .collect();
    let mut out = b"CHNKINK ".to_vec();
    out.resize(24, 0);
    out[13] = all.len() as u8;
    out.extend(words(&[0x200, all.len() as i32, -1, -1]));
    let mut at = 0x200;
    for (name, data) in &all {
        out.extend(words(&[24]));
        out.extend(*name);
        out.extend(words(&[0, 0, 0]));
        out.extend(*name);
        out.extend(long(at));
        out.extend(long(data.len()));
        at += data.len();
    }
    out.resize(0x200, 0);
    all.iter().for_each(|(_, data)| out.extend(*data));
    out
}

/// A page with looks: up to where in the text each holds, and its codes.
pub(crate) fn looks(said: &[(usize, &[u8])]) -> Vec<u8> {
    let mut out = words(&[said.len() as i32, 0]);
    out.extend(long(0x200));
    said.iter().for_each(|(end, _)| out.extend(long(0x200 + end)));
    let mut place = 512;
    let mut places = Vec::new();
    let mut end = Vec::new();
    for (_, codes) in said {
        if codes.is_empty() {
            places.push(0);
            continue;
        }
        place -= codes.len() + 1;
        places.push(place as i32);
        end.splice(0..0, [&[codes.len() as u8][..], codes].concat());
    }
    out.extend(words(&places));
    out.resize(512 - end.len(), 0);
    out.extend(end);
    out
}

/// A list of fonts with their numbers.
pub(crate) fn fonts(all: &[(&[u8], i32)]) -> Vec<u8> {
    let mut places = Vec::new();
    let mut names = Vec::new();
    for (name, number) in all {
        places.push((2 * all.len() + names.len()) as i32);
        names.push(name.len() as u8);
        names.extend(*name);
        names.extend(words(&[*number, 0]));
    }
    let list = [words(&[all.len() as i32, -1, 4, 0]), words(&places), names].concat();
    [words(&[list.len() as i32]), list].concat()
}

/// The settings of version 4, by their codes.
pub(crate) fn dop(all: &[(u8, i32)]) -> Vec<u8> {
    let codes: Vec<u8> =
        all.iter().flat_map(|(code, value)| [vec![*code], words(&[*value])].concat()).collect();
    [vec![codes.len() as u8 + 1], codes].concat()
}

/// A file of version 4 with these streams.
pub(crate) fn ole(streams: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = Writer::new([0; 16]);
    writer.add("MM", words(&[0x444e, 1, 0, 0, 0, 0, 4]));
    streams.iter().for_each(|(name, data)| writer.add(name, data.clone()));
    writer.finish().unwrap()
}

/// A file with something of everything, of each version.
pub(crate) fn all() -> [Vec<u8>; 4] {
    let old = |version: u32| {
        let look: &[u8] = if version == 4 { &[1, 0, 20, 14, 1] } else { &[2, 0, 20, 14, 1, 1] };
        let mut out = [
            head(version, 1, 0),
            settings([120, 120, 120, 150], b"&CNotes&R&P", b"&D", [3, 12, 0]),
            ruler(b'C', 1, [468, 0, 0], &[]),
            line(&[look, b"A title"].concat()),
            ruler(b'L', 2, [400, 36, 18], &[72, 0x4000 | 200]),
            record(0, [5, 12], b"one\ttwo "),
            record(0x20, [6, 0], b"three"),
            line(b""),
            picture(5, [2, 40, 42, 100]),
        ]
        .concat();
        if version == 8 {
            let things = [
                [drawn(true, 7, 0, [20, 0], [0, 0, 60, 40]), long(pict().len()).to_vec(), pict()].concat(),
                [
                    drawn(true, 9, 0, [20, 0], [0, 0, 90, 40]),
                    boxed(true, 1, b"a\rb", &[[3, 1, 9]], &[[0, 0]]),
                ]
                .concat(),
                drawn(true, 1, 0, [0, 0], [0, 0, 9, 9]),
            ];
            out.extend(record(3, [0; 2], &list(true, &things)));
        }
        out
    };
    // A group of two shapes, and a box.
    let group = [
        [drawn(false, 8, 0, [0; 2], [0, 0, 90, 90]), vec![0; 28], words(&[2])].concat(),
        [drawn(false, 5, 0, [0; 2], [0, 0, 9, 9]), words(&[0, 2, 0, 0]), vec![0; 16]].concat(),
        [drawn(false, 4, 0, [0; 2], [0, 0, 9, 9]), vec![0; 12]].concat(),
    ];
    let text = boxed(false, 0, b"box", &[[3, 0, 9]], &[[0, 0]]);
    let things = [group.concat(), [drawn(false, 9, 0, [0; 2], [0, 0, 9, 9]), text].concat()];
    let merge = [&[6][..], &name(b"People", 32), &name(b"Town", 64)].concat();
    let three = [
        head(9, 1, 3),
        band(&[ruler(b'L', 1, [468, 0, 0], &[]), line(b"above \x18")]),
        band(&[ruler(b'C', 1, [468, 0, 0], &[]), line(b"below \x17\0\0")]),
        record(2, [0; 2], &[print_record(), words(&[120, 120, 120, 120]), vec![0; 26]].concat()),
        list_record(&list(false, &things)),
        ruler(b'F', 3, [468, 0, 0], &[]),
        line(&[b"from ", &merge[..], b"\x14\0\0."].concat()),
    ];
    let frame = |end: usize| {
        let mut data = vec![0; 48];
        data.extend(long(end));
        data.extend([0; 2]);
        [drawn(false, 15, 1, [0; 2], [0, 10, 90, 40]), data, long(3).to_vec(), vec![1; 3]].concat()
    };
    let fonts = || (b"FONT", fonts(&[(b"Geneva", 3), (b"Times", 20)]));
    let main = chunks(
        b"Title\rtext\r",
        &[
            (
                b"FDPP",
                looks(&[(6, &[0x1b, 2]), (11, &[0x23, 0xff, 0xfe, 0x24, 0, 9, 0x27, 0, 1, 0, 72, 0, 0])]),
            ),
            (b"FDPC", looks(&[(5, &[4, 1, 0x0e, 0, 1, 0x0f, 0, 18]), (11, &[])])),
            (b"DOP ", dop(&[(0x41, 612), (0x42, 792), (0x43, 72), (0x48, 10), (0x62, 0x31)])),
            fonts(),
            (b"PGD ", [words(&[1, 2, 1]), long(0).to_vec(), long(11).to_vec()].concat()),
            (b"RBDR", list(false, &[frame(4)])),
        ],
    );
    let token = [words(&[1, 100, 0]), long(0).to_vec(), long(2).to_vec(), words(&[4]), vec![0; 98]].concat();
    let header = chunks(
        b"#\r",
        &[
            (b"FDPC", looks(&[(1, &[3, 1, 0x12, 1]), (2, &[])])),
            fonts(),
            (b"DOP ", dop(&[(0x42, 13)])),
            (b"TOKN", token),
        ],
    );
    let four = ole(&[
        ("MN0", main),
        ("MacWorks/QHdr", header),
        ("MacWorks/QFtr", chunks(b"foot\r", &[])),
        ("MacWorks/QFrm8", chunks(b"box\r", &[fonts()])),
    ]);
    [old(4), old(8), three.concat(), four]
}
