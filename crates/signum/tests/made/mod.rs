//! Files made here, as Signum! would write them. The widths of the letters are our own.

#![allow(dead_code, reason = "not every test needs all of it")]

/// Bits of a line.
pub(crate) const MAIN: u16 = 0x0400;
pub(crate) const FIRST: u16 = 0x0800;
/// Bits of a letter.
pub(crate) const SMALL: u16 = 0x01;
pub(crate) const TALL: u16 = 0x02;
pub(crate) const ITALIC: u16 = 0x04;
pub(crate) const BOLD: u16 = 0x08;
pub(crate) const WIDE: u16 = 0x10;
/// This one is in the other word of a letter.
pub(crate) const UNDERLINED: u16 = 0x20;

/// How far lines are apart, and where the right margin is.
pub(crate) const PITCH: u16 = 11;
pub(crate) const RIGHT: u16 = 495;
/// How high a page is, its header and its footer.
pub(crate) const HEIGHT: u16 = 561;
pub(crate) const HEADER: u16 = 37;
pub(crate) const FOOTER: u16 = 16;

/// How wide a letter is here.
pub(crate) fn width(letter: u8) -> u16 {
    match letter {
        b'i' | b'j' | b'l' | b'.' | b',' | b':' | b';' | b'!' | b'\'' => 4,
        b'f' | b't' | b'r' | b'I' | b'(' | b')' => 5,
        b'm' | b'M' | b'W' => 12,
        b'A'..=b'Z' => 9,
        _ => 7,
    }
}

const BLANK: u16 = 7;

/// How wide a text is.
pub(crate) fn wide(text: &str) -> u16 {
    text.bytes().map(|letter| if letter == b' ' { BLANK } else { width(letter) }).sum()
}

/// The letters of a text that begins at a place.
pub(crate) fn at(start: u16, text: &str) -> Vec<u8> {
    looking(start, 0, 0, text)
}

/// The same in one of the fonts, and with some bits.
pub(crate) fn looking(start: u16, font: u16, look: u16, text: &str) -> Vec<u8> {
    let mut data = Vec::new();
    let mut distance = start;
    for letter in text.bytes() {
        if letter == b' ' {
            distance += BLANK;
            continue;
        }
        data.extend(letter_at(letter, font, look, distance));
        distance = width(letter) * if look & WIDE == 0 { 1 } else { 2 };
    }
    data
}

/// One letter, in two bytes if it fits.
pub(crate) fn letter_at(code: u8, font: u16, look: u16, distance: u16) -> Vec<u8> {
    if look == 0 && font < 4 && distance < 64 {
        (0x8000 | distance << 9 | font << 7 | u16::from(code)).to_be_bytes().to_vec()
    } else {
        let line = if look & UNDERLINED == 0 { 0 } else { 0x4000 };
        [line | font << 7 | u16::from(code), (look & 0x1f) << 11 | distance]
            .iter()
            .flat_map(|word| word.to_be_bytes())
            .collect()
    }
}

/// A line that stands so much lower than the one before.
pub(crate) fn line(lower: u16, flags: u16, letters: &[u8]) -> Vec<u8> {
    let len = 2 + letters.len() as u16;
    let head = [lower.wrapping_sub(1), len, flags];
    [head.iter().flat_map(|word| word.to_be_bytes()).collect(), letters.to_vec()].concat()
}

/// What the text has at the beginning of a page.
pub(crate) fn begin(page: u16) -> Vec<u8> {
    line(16, 0xc080, &page.to_be_bytes())
}

/// And at its end.
pub(crate) fn end(page: u16) -> Vec<u8> {
    line(1, 0xa080, &page.to_be_bytes())
}

/// A page of the text with these lines, of which the first is the first one below the header.
pub(crate) fn page(index: u16, lines: &[Vec<u8>]) -> Vec<u8> {
    [begin(index), line(HEADER + 1 - PITCH, 0, &[]), lines.concat(), end(index)].concat()
}

/// What the list of the pages says of one.
pub(crate) fn sheet(index: u16, number: u16) -> [u16; 8] {
    [index, index + 1, number, HEIGHT, 0, RIGHT, HEADER, FOOTER]
}

pub(crate) fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [name.as_slice(), &(data.len() as u32).to_be_bytes(), data].concat()
}

/// The end of a text: the head of a line that has none.
pub(crate) const END: [u8; 4] = [0, 0xf9, 4, 0xa9];

/// A file with some fonts, pages and text, and with what [`pictures`] makes.
pub(crate) fn file(fonts: &[&[u8]], sheets: &[[u16; 8]], text: &[Vec<u8>], pictures: &[u8]) -> Vec<u8> {
    let mut names = vec![0; 80];
    for (name, font) in names.chunks_mut(10).zip(fonts) {
        name[..font.len()].copy_from_slice(font);
    }
    let mut settings = vec![0; 110];
    settings[0x50..0x56].copy_from_slice(&[0, BLANK as u8, 0, 0, 0, PITCH as u8]);
    let mut pages = vec![0; 32];
    pages[3] = sheets.len() as u8;
    for sheet in sheets {
        pages.extend(sheet.iter().flat_map(|word| word.to_be_bytes()));
        pages.extend([0; 18]);
    }
    let text = text.concat();
    let text = [(text.len() as u32).to_be_bytes().as_slice(), &text, &END].concat();
    [
        b"sdoc0001".to_vec(),
        128_u32.to_be_bytes().to_vec(),
        vec![0; 128],
        chunk(b"cset", &names),
        chunk(b"sysp", &settings),
        chunk(b"pbuf", &pages),
        chunk(b"tebu", &text),
        chunk(b"hcim", pictures),
    ]
    .concat()
}

/// A file with one page and one font.
pub(crate) fn simple(lines: &[Vec<u8>]) -> Vec<u8> {
    file(&[b"GROTMED"], &[sheet(0, 1)], &[page(0, lines)], &[])
}

/// What the file says of where a picture stands: its page, its place, its size there, how far its top is above that place, and the part
/// that is shown.
pub(crate) fn placed(
    page: u16,
    [x, y]: [u16; 2],
    size: [u16; 2],
    above: u16,
    shown: [u16; 4],
    which: u16,
) -> [u16; 16] {
    let [left, top, wide, high] = shown;
    [page, x, y, size[0], size[1], above, left, top, wide, high, 0, 90, 90, which, 0, 0]
}

/// Pictures and where they stand.
pub(crate) fn pictures(placed: &[[u16; 16]], pictures: &[Vec<u8>]) -> Vec<u8> {
    let places: Vec<u8> = placed.iter().flatten().flat_map(|word| word.to_be_bytes()).collect();
    let mut head = (places.len() as u32).to_be_bytes().to_vec();
    head.extend([pictures.len() as u16, placed.len() as u16].iter().flat_map(|count| count.to_be_bytes()));
    head.resize(16, 0);
    [head, places, pictures.concat()].concat()
}

/// A picture of 40 by 30 dots in three by two blocks, of which the second row has nothing. `bits` say how the blocks are packed.
pub(crate) fn picture(pattern: [u8; 2], bits: &str, bytes: &[u8]) -> Vec<u8> {
    let bits: Vec<u8> = bits
        .bytes()
        .filter(|&bit| bit != b' ')
        .collect::<Vec<u8>>()
        .chunks(8)
        .map(|eight| eight.iter().enumerate().fold(0, |byte, (at, &bit)| byte | (bit - b'0') << (7 - at)))
        .collect();
    let rest = 32 + bits.len() + bytes.len();
    let mut data = (32 + rest as u32).to_be_bytes().to_vec();
    data.extend(b"A.PIC");
    data.resize(32, 0);
    data.extend((rest as u32).to_be_bytes());
    data.extend([40_u16, 30, 3, 2].iter().flat_map(|word| word.to_be_bytes()));
    data.extend([bits.len() as u32, bytes.len() as u32].iter().flat_map(|len| len.to_be_bytes()));
    data.extend(pattern);
    data.resize(64, 0);
    [data, bits, bytes.to_vec()].concat()
}
