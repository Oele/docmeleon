//! Files of KindWords, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

/// How most paragraphs stand.
pub(crate) const PLAIN: [u8; 17] = ruler([0, 5, 75, 5], &[0, 5], 1);

pub(crate) const fn ruler(start: [u8; 4], stops: &[u8], spacing: u8) -> [u8; 17] {
    let mut ruler = [0; 17];
    let mut at = 0;
    while at < 4 + stops.len() {
        ruler[at] = if at < 4 { start[at] } else { stops[at - 4] };
        at += 1;
    }
    ruler[16] = spacing;
    ruler
}

pub(crate) fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = [&name[..], &(data.len() as u32).to_be_bytes(), data].concat();
    chunk.resize(chunk.len().next_multiple_of(2), 0);
    chunk
}

/// A page of so many lines, of which some are free at the top and at the bottom.
pub(crate) fn page([lines, top, bottom]: [u16; 3]) -> Vec<u8> {
    let page = [0x200, lines, 2, 0, 1, 0, top, bottom];
    chunk(b"TCPP", &page.iter().flat_map(|number| number.to_be_bytes()).collect::<Vec<_>>())
}

pub(crate) fn version() -> Vec<u8> {
    chunk(b"KWVR", &[0, 6])
}

/// Text below a ruler.
pub(crate) fn text(ruler: [u8; 17], text: &[u8]) -> Vec<u8> {
    [chunk(b"TCPH", &ruler), chunk(b"CHRS", text)].concat()
}

/// A form with text.
pub(crate) fn form(chunks: &[Vec<u8>]) -> Vec<u8> {
    chunk(b"FORM", &[b"FTXT".to_vec(), chunks.concat()].concat())
}

/// A picture of eight dots.
pub(crate) fn picture() -> Vec<u8> {
    let head = [0, 8, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 5, 11, 2, 0x80, 0, 200];
    chunk(b"FORM", &[b"ILBM".to_vec(), chunk(b"BMHD", &head), chunk(b"BODY", &[0xaa, 0])].concat())
}

pub(crate) fn file(forms: &[Vec<u8>]) -> Vec<u8> {
    chunk(b"CAT ", &[b"    ".to_vec(), forms.concat()].concat())
}

/// A file with nothing but text of version 2.
pub(crate) fn plain(letters: &[u8]) -> Vec<u8> {
    file(&[form(&[page([66, 3, 3]), version(), text(PLAIN, letters)])])
}
