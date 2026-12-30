//! Makes files as Apple's note describes them.

#![allow(dead_code, reason = "not every test needs all of it")]

/// What codes in the text are.
pub(crate) const PAGE: &[u8] = &[5];
pub(crate) const DATE: &[u8] = &[6];
pub(crate) const TIME: &[u8] = &[7];

pub(crate) const TIMES: u16 = 20;
pub(crate) const HELVETICA: u16 = 21;
pub(crate) const SHASTON: u16 = 0xfffe;

/// The header of a paragraph: the looks of its first letter.
pub(crate) fn first(font: u16, style: u8, size: u8, color: u8) -> Vec<u8> {
    let [low, high] = font.to_le_bytes();
    vec![low, high, style, size, color, 0, 0]
}

/// A paragraph of plain Times.
pub(crate) fn plain(text: &[u8]) -> Vec<u8> {
    [&first(TIMES, 0, 12, 0), text, b"\r"].concat()
}

pub(crate) fn ruler(bits: u16, sides: [i16; 3], tabs: &[(i16, i16)]) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend([1u16, bits].iter().flat_map(|n| n.to_le_bytes()));
    data.extend(sides.iter().flat_map(|n| n.to_le_bytes()));
    data.extend((tabs.len() as u16).to_le_bytes());
    data.extend(tabs.iter().flat_map(|tab| [tab.0, tab.1]).flat_map(i16::to_le_bytes));
    data.resize(52, 0);
    data
}

/// The ruler that a new document has.
pub(crate) fn usual() -> Vec<u8> {
    ruler(0x11, [40, 40, 560], &[])
}

/// One of the three texts: paragraphs with the number of their ruler, or `None` where a page ends.
#[derive(Clone, Default)]
pub(crate) struct Text {
    pub(crate) rulers: Vec<Vec<u8>>,
    pub(crate) paragraphs: Vec<Option<(u16, Vec<u8>)>>,
    /// How many paragraphs are in a block.
    pub(crate) in_block: usize,
}

impl Text {
    pub(crate) fn new(rulers: &[Vec<u8>], paragraphs: &[(u16, &[u8])]) -> Text {
        let paragraphs = paragraphs.iter().map(|&(ruler, data)| Some((ruler, data.to_vec()))).collect();
        Text { rulers: rulers.to_vec(), paragraphs, in_block: 2 }
    }

    fn data(&self) -> Vec<u8> {
        let mut entries = Vec::new();
        let mut blocks: Vec<Vec<u8>> = vec![Vec::new()];
        let mut count = 0;
        for paragraph in &self.paragraphs {
            if count > 0 && paragraph.is_some() && count % self.in_block.max(1) == 0 {
                blocks.push(Vec::new());
            }
            let block = blocks.len() - 1;
            let offset = 4 + blocks[block].len();
            let ruler = paragraph.as_ref().map_or(0, |one| one.0);
            let words = [block as u16, offset as u16, paragraph.is_none().into(), ruler, 16, 1];
            entries.extend(words.iter().flat_map(|n| n.to_le_bytes()));
            if let Some((_, data)) = paragraph {
                blocks[block].extend(data);
                count += 1;
            }
        }
        let mut all = (self.paragraphs.len() as u16).to_le_bytes().to_vec();
        all.extend(entries);
        all.extend(self.rulers.concat());
        for block in blocks {
            let len = block.len() + 4;
            all.extend((len as u32).to_le_bytes());
            all.extend([len as u16; 2].iter().flat_map(|n| n.to_le_bytes()));
            all.extend(block);
        }
        all
    }
}

/// The header of a file with these texts, and the texts.
pub(crate) fn file(body: &Text, header: Option<&Text>, footer: Option<&Text>) -> Vec<u8> {
    let mut data = vec![0; 668];
    put(&mut data, 0, &[0x1011, 282, 48]);
    put(&mut data, 54, &[64]);
    let colors = [0, 0xf00, 0xf0, 0xfff, 0, 0xf, 0xff0, 0xfff];
    put(&mut data, 56, &colors);
    put(&mut data, 72, &colors);
    put(&mut data, 120, &[160, 514, 1, 72, 80, 0, 0, 756, 640]);
    put(&mut data, 138, &[-18i16 as u16, -20i16 as u16, 774, 660]);
    put(&mut data, 282, &[2, 0, 0]);
    put(&mut data, 344, &[16, 16]);
    for (number, text) in [Some(body), Some(body), header, footer].into_iter().enumerate() {
        let at = 348 + 80 * number;
        put(&mut data, at + 14, &[18, 18]);
        if let Some(text) = text {
            put(&mut data, at + 10, &[text.paragraphs.len() as u16]);
        }
    }
    for text in [Some(body), header, footer].into_iter().flatten() {
        data.extend(text.data());
    }
    data
}

/// A file with nothing but these paragraphs of the usual ruler.
pub(crate) fn simple(paragraphs: &[Vec<u8>]) -> Vec<u8> {
    let paragraphs: Vec<(u16, &[u8])> = paragraphs.iter().map(|data| (0, &data[..])).collect();
    file(&Text::new(&[usual()], &paragraphs), None, None)
}

pub(crate) fn put(data: &mut [u8], at: usize, words: &[u16]) {
    for (number, word) in words.iter().enumerate() {
        data[at + 2 * number..at + 2 * number + 2].copy_from_slice(&word.to_le_bytes());
    }
}
