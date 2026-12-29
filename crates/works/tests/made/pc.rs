//! Files of Works for DOS, and of Works 2 to 4 for Windows.

use super::little::{longs, words};
use super::storage::ole;

/// Where the text starts.
pub(crate) const TEXT: usize = 0x100;

/// A paragraph: the codes of how it stands, and its text in pieces, each with its look.
pub(crate) type Para<'a> = (&'a [u8], &'a [(&'a [u8], &'a [u8])]);

/// What a file has besides its text.
#[derive(Clone, Copy)]
pub(crate) struct Extra<'a> {
    /// The two numbers at the start of the file.
    pub mark: [u16; 2],
    /// Each with its code, its family and its name.
    pub fonts: &'a [(u8, u8, &'a [u8])],
    pub header: &'a [u8],
    pub footer: &'a [u8],
    /// How many of the first paragraphs are the header; the one after them is the footer.
    pub bands: Option<usize>,
    /// Where the marks of notes are, and where the texts of these start, in the text.
    pub notes: &'a [[u32; 2]],
    /// Where pictures and objects are; the first word of each and its size; and its data.
    pub things: &'a [(u32, u16, [u16; 2], &'a [u8])],
    /// How many bookmarks there are.
    pub bookmarks: usize,
    /// Other words of the head, by their places.
    pub head: &'a [(usize, u16)],
}

pub(crate) const PLAIN: Extra<'_> = Extra {
    mark: [0xfe01, 0x4c0d],
    fonts: &[(0, 0x20, b"Arial"), (1, 0x10, b"Times New Roman")],
    header: b"",
    footer: b"",
    bands: None,
    notes: &[],
    things: &[],
    bookmarks: 0,
    head: &[],
};

/// Puts looks in pages of 128 bytes, and adds them and the list of them to a file. Each run has its length and what is said.
fn pages(file: &mut Vec<u8>, at: usize, runs: &[(usize, Vec<u8>)]) {
    let mut place = TEXT;
    let (mut firsts, mut numbers) = (Vec::new(), Vec::new());
    for runs in runs.chunks(5) {
        file.resize(file.len().next_multiple_of(128), 0);
        numbers.push((file.len() / 128) as u16);
        firsts.push(place as u32);
        let mut page = vec![0; 128];
        page[127] = runs.len() as u8;
        let mut top = 127;
        for (n, (len, said)) in runs.iter().enumerate() {
            page[4 * n..4 * n + 4].copy_from_slice(&longs(&[place as u32]));
            place += len;
            page[4 * n + 4..4 * n + 8].copy_from_slice(&longs(&[place as u32]));
            if !said.is_empty() {
                top -= said.len() + 1;
                page[top] = said.len() as u8;
                page[top + 1..top + 1 + said.len()].copy_from_slice(said);
            }
        }
        // Where each of them is comes after the places.
        let mut top = 127;
        for (n, (_, said)) in runs.iter().enumerate() {
            top -= if said.is_empty() { 0 } else { said.len() + 1 };
            page[4 * (runs.len() + 1) + n] = if said.is_empty() { 0 } else { top as u8 };
        }
        file.extend(page);
    }
    firsts.push(place as u32);
    table(file, at, &[longs(&firsts), words(&numbers)].concat());
}

/// Adds a part, and says in the head where it is.
fn table(file: &mut Vec<u8>, at: usize, data: &[u8]) {
    let place = file.len() as u32;
    file[at..at + 4].copy_from_slice(&longs(&[place]));
    file[at + 4..at + 6].copy_from_slice(&words(&[data.len() as u16]));
    file.extend(data);
}

/// A file.
pub(crate) fn file(paragraphs: &[Para<'_>], extra: Extra<'_>) -> Vec<u8> {
    let mut out = vec![0; TEXT];
    let (mut looks, mut stands, mut ends) = (Vec::new(), Vec::new(), Vec::new());
    for (stand, pieces) in paragraphs {
        let start = out.len();
        for (text, look) in *pieces {
            out.extend(*text);
            looks.push((text.len(), look.to_vec()));
        }
        out.extend(b"\r\n");
        looks.push((2, pieces.last().map_or(Vec::new(), |piece| piece.1.to_vec())));
        // Three bytes come first that are always 0.
        let said = if stand.is_empty() { Vec::new() } else { [&[0; 3], *stand].concat() };
        stands.push((out.len() - start, said));
        ends.push(out.len() as u32);
    }
    let end = out.len() as u32;
    pages(&mut out, 0x2e, &looks);
    pages(&mut out, 0x34, &stands);
    if !extra.header.is_empty() {
        table(&mut out, 0x3a, extra.header);
    }
    if !extra.footer.is_empty() {
        table(&mut out, 0x40, extra.footer);
    }
    if !extra.notes.is_empty() {
        let list = |which: usize| -> Vec<u32> {
            extra.notes.iter().map(|note| note[which]).chain([end - TEXT as u32]).collect()
        };
        let marks = [longs(&list(0)), vec![0; 12 * extra.notes.len()]].concat();
        table(&mut out, 0x4c, &marks);
        table(&mut out, 0x52, &longs(&list(1)));
    }
    if extra.bookmarks > 0 {
        table(&mut out, 0x58, &vec![0; 4 + 20 * extra.bookmarks]);
    }
    let fonts: Vec<Vec<u8>> = extra
        .fonts
        .iter()
        .map(|(code, family, name)| [&[*code, *family, name.len() as u8], *name].concat())
        .collect();
    table(&mut out, 0x5e, &fonts.concat());
    if !extra.things.is_empty() {
        let mut list: Vec<u32> = extra.things.iter().map(|thing| thing.0).collect();
        list.push(end - TEXT as u32);
        let mut entries = longs(&list);
        for (_, kind, [width, height], data) in extra.things {
            let mut entry = words(&[*kind, 0, 0, 2880, 1440, *width, *height]);
            entry.extend(longs(&[data.len() as u32, out.len() as u32]));
            entry.resize(36, 0);
            entries.extend(entry);
            out.extend(*data);
        }
        table(&mut out, 0x80, &entries);
    }
    let len = out.len() as u32;
    let mut say = |at: usize, bytes: Vec<u8>| out[at..at + bytes.len()].copy_from_slice(&bytes);
    say(0, words(&extra.mark));
    say(0x14, words(&[720]));
    let (header, footer) = match extra.bands {
        Some(count) => (TEXT as u32, if count == 0 { TEXT as u32 } else { ends[count - 1] }),
        None => (u32::MAX, u32::MAX),
    };
    say(0x1a, longs(&[header, footer, TEXT as u32, end, len]));
    say(0x64, words(&[1440, 1440, 1800, 1800, 15840, 12240, 1, 0, 0, 720, 1080]));
    for &(at, word) in extra.head {
        say(at, words(&[word]));
    }
    out
}

/// A document of Works 3 or 4: the file in a stream, and other streams beside it.
pub(crate) fn in_ole(main: Vec<u8>, others: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut all = vec![("MN0", main)];
    all.extend(others.iter().cloned());
    ole(&all)
}

/// A metafile that draws nothing, and before it how large it is: one inch.
pub(crate) fn metafile() -> Vec<u8> {
    let mut out = words(&[8, 2540, 2540, 0]);
    out.extend(words(&[1, 9, 0x300, 16, 0, 0, 4, 0, 0, 4, 0, 0x102, 1, 3, 0, 0]));
    out
}

/// Files with much of what the reader knows.
pub(crate) fn all() -> Vec<Vec<u8>> {
    let bold: &[u8] = &[1, 0x18, 1, 0, 28];
    let paragraphs: &[Para<'_>] = &[
        (b"\x05\x01\x0f\x05\0\x01\xa0\x05\x0a", &[(b"One ", b""), (b"two\tthree", bold)]),
        (b"\x12\xd0\x02\x14\x30\xfd\x0e\x01", &[(b"A note", b""), (b"\x06", b"\0\x02"), (b" here", b"")]),
        (b"\x09\x02\x0a\x01\x0b\x01", &[(b"\x07", b"\0\x02"), (b"\x02", b"\0\x02"), (b"\x0cmore", bold)]),
        (b"", &[(b"\x06", b"\0\x02"), (b" The note", b"")]),
    ];
    let metafile = metafile();
    let things: &[(u32, u16, [u16; 2], &[u8])] = &[(29, 3, [1440, 720], &metafile)];
    let extra = Extra { notes: &[[21, 38]], things, header: b"&lA&cPage &p", footer: b"&d", ..PLAIN };
    let dos = Extra { mark: [0xfe01, 1], fonts: &[], things: &[], ..extra };
    let bands = Extra { mark: [0xfe06, 0x5375], bands: Some(1), notes: &[], things: &[], ..extra };
    let presentation =
        [longs(&[!0, 3, 4, 1, !0, 0, 0, 2540, 1270, 32]), metafile[8..].to_vec(), vec![0; 8]].concat();
    let object: &[(u32, u16, [u16; 2], &[u8])] = &[(29, 4, [0, 0], b"MO\x07\0\0\0")];
    let with_object = Extra { mark: [0xfe04, 0x4e27], things: object, notes: &[], ..extra };
    vec![
        file(paragraphs, extra),
        file(paragraphs, dos),
        in_ole(file(paragraphs, bands), &[]),
        in_ole(file(paragraphs, with_object), &[("MatOST/MatadorObject7/\u{2}OlePres000", presentation)]),
    ]
}
