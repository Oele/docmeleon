//! Files of Pocket Word, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

/// How a paragraph stands: the first line, the left indent, a bullet and the alignment.
pub(crate) type Stand = (i16, i16, bool, u8);

/// What most paragraphs begin with: the first font, at 10 points.
pub(crate) const START: &[u8] = b"\xe5\x01\x00\xe6\x0a\x00";
pub(crate) const END: &[u8] = b"\xc4\x00";
/// The paper of nearly all files: letter, with margins of an inch.
pub(crate) const LETTER: [u32; 6] = [12_240, 15_840, 1440, 1440, 1440, 1440];

fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// A block, filled up to whole numbers of four bytes.
pub(crate) fn block(kind: u16, number: u16, data: &[u8]) -> Vec<u8> {
    let mut data = data.to_vec();
    data.resize(data.len().next_multiple_of(4), 0);
    [words(&[kind, number, (data.len() / 4) as u16]), data].concat()
}

pub(crate) fn fonts(names: &[(u16, &str)]) -> Vec<u8> {
    let mut data = words(&[2, 10, names.len() as u16, 0, 0, 0, 0, 0]);
    for (number, name) in names {
        let mut font = words(&[*number, 1, 0, 0, 0, 0, 0, 0]);
        font.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
        font.resize(80, 0);
        data.extend(font);
    }
    block(0, 2, &data)
}

/// The paper: how wide and how high, and the margins: left, right, top and bottom.
pub(crate) fn paper([width, height, margins @ ..]: [u32; 6]) -> Vec<u8> {
    let long = [0x1_0010, width, height, 240].into_iter().chain(margins).chain([0; 13]);
    block(7, 6, &long.flat_map(u32::to_le_bytes).collect::<Vec<_>>())
}

/// How the document is shown, on a computer in this language.
pub(crate) fn view(language: u16) -> Vec<u8> {
    let mut data = vec![0; 54];
    data.extend(words(&[0, language, language, 1252, 0x101]));
    block(8, 7, &data)
}

pub(crate) fn paragraph(number: u16, (first, left, bullet, alignment): Stand, text: &[u8]) -> Vec<u8> {
    let bullet = if bullet { 0xff } else { 0 };
    let stand = [0, first as u16, left as u16, 0, bullet | u16::from(alignment) << 8, 0, 0];
    let head = [words(&[1, text.len() as u16, 1, 0, number + 1]), words(&stand)].concat();
    let lines = block(0x42, number + 1, &[0; 12]);
    [block(0x41, number, &[&head, text].concat()), lines].concat()
}

/// A paragraph at the edge, that has a start and an end.
pub(crate) fn plain(text: &[u8]) -> Vec<u8> {
    paragraph(35, (0, 0, false, 0), &[START, text, END].concat())
}

/// A file with these paragraphs, on this paper.
pub(crate) fn on(sizes: [u32; 6], paragraphs: &[Vec<u8>]) -> Vec<u8> {
    let fonts = fonts(&[(1, "Tahoma"), (2, "Times New Roman"), (3, "")]);
    let head = [b"{\\pwi\x15\0\0\x01\x01\x06\0\0\0".to_vec(), fonts, block(0x14, 4, &[0; 4])].concat();
    let order = block(0x40, 8, &[0; 24]);
    let end = [block(0x82, 9, &words(&[9, 3, 0x82])), vec![0; 8]].concat();
    let parts = [head, block(0x15, 5, &[0; 4]), paper(sizes), view(0x413), order, paragraphs.concat(), end];
    parts.concat()
}

pub(crate) fn file(paragraphs: &[Vec<u8>]) -> Vec<u8> {
    on(LETTER, paragraphs)
}

/// Something that the program keeps from a document of Word, in the two ways in which files have it.
pub(crate) fn kept(what: u16, value: Option<u32>, is_old: bool) -> Vec<u8> {
    let code: [u8; 2] = match (is_old, value) {
        (true, None) => [0xef, 0x11],
        (true, Some(_)) => [0xf1, 0x13],
        (false, None) => [0xc4, 0x19],
        (false, Some(_)) => [0xc4, 0x1b],
    };
    let value = value.map_or(Vec::new(), |value| value.to_le_bytes().to_vec());
    [&code[..], &what.to_le_bytes(), &value].concat()
}
