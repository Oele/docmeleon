//! Small files for the tests, made code by code.
//!
//! Lengths are in 1/1200 inch, and places from the left edge of the paper, as in the files. What held before a code is left zero, as
//! a program does that makes such a file itself.

#![allow(dead_code, unreachable_pub, reason = "a module of tests, of which each uses some")]

use docmeleon_core::{Length, Unit};
use docmeleon_wordperfect::{Code, File, Packet, Parts, Version};

/// Puts pieces of a text after each other.
macro_rules! text {
    ($($piece:expr),* $(,)?) => {{
        let mut all: Vec<u8> = Vec::new();
        $(all.extend_from_slice($piece.as_ref());)*
        all
    }};
}
pub(crate) use text;

/// Ends of lines and of pages: hard ones, soft ones, and a hard return where a page ends.
pub const HRT: [u8; 1] = [0x0a];
pub const HPG: [u8; 1] = [0x0c];
pub const SRT: [u8; 1] = [0x0d];
pub const SPG: [u8; 1] = [0x0b];
pub const HRT_SPG: [u8; 1] = [0x8c];
/// The end of text in the middle or at the right.
pub const END_CENTER: [u8; 1] = [0x83];
pub const COLUMNS_ON: [u8; 1] = [0x87];
pub const COLUMNS_OFF: [u8; 1] = [0xaf];
pub const PAGE_NUMBER: [u8; 1] = [0x02];
/// The number of a note, in the note.
pub const NOTE_NUMBER: [u8; 1] = [0x8d];

/// Attributes.
pub const VERY_LARGE: u8 = 1;
pub const FINE: u8 = 4;
pub const ITALIC: u8 = 8;
pub const REDLINE: u8 = 10;
pub const BOLD: u8 = 12;
pub const UNDERLINE: u8 = 14;

pub fn wpu(n: i64) -> Length {
    Length::new(n, Unit::per_inch(1200))
}

pub fn fixed(code: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    assert!(Code::Fixed(code, data).put(&mut out), "{code:x} has another length");
    out
}

pub fn group(group: u8, which: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    assert!(Code::Group(group, which, data).put(&mut out));
    out
}

pub fn words(all: &[u16]) -> Vec<u8> {
    all.iter().flat_map(|word| word.to_le_bytes()).collect()
}

pub fn on(attribute: u8) -> Vec<u8> {
    fixed(0xc3, &[attribute])
}

pub fn off(attribute: u8) -> Vec<u8> {
    fixed(0xc4, &[attribute])
}

/// A tab and what is like it, by its flags; to this place, or 0 where the program has to work it out.
pub fn jump(flags: u8, to: u16) -> Vec<u8> {
    fixed(0xc1, &text![[flags], words(&[0, to, 0])])
}

pub fn tab(to: u16) -> Vec<u8> {
    jump(0, to)
}

pub fn center() -> Vec<u8> {
    jump(0xe0, 0)
}

pub fn flush_right() -> Vec<u8> {
    jump(0x60, 0)
}

pub fn margin_release(to: u16) -> Vec<u8> {
    jump(0x80, to)
}

/// An indent to this place, at both sides if `more` is said: how much that is at each.
pub fn indent(to: u16, more: Option<u16>) -> Vec<u8> {
    fixed(0xc2, &text![[u8::from(more.is_some())], words(&[more.unwrap_or(0), 0, to, 0])])
}

pub fn block(is_on: bool) -> Vec<u8> {
    fixed(0xc5, &[u8::from(!is_on), 0, 0])
}

pub fn line_height(height: u16) -> Vec<u8> {
    group(0xd0, 0, &words(&[0, height]))
}

pub fn margins(left: u16, right: u16) -> Vec<u8> {
    group(0xd0, 1, &words(&[0, 0, left, right]))
}

/// In 256ths of a line.
pub fn spacing(lines: u16) -> Vec<u8> {
    group(0xd0, 2, &words(&[0, lines]))
}

/// Tab stops with their kinds, along with a left margin or at fixed places. WordPerfect 5.0 has no word on that.
pub fn ruler(stops: &[(u16, u8)], margin: Option<u16>, version: Version) -> Vec<u8> {
    let mut places = [0xffff; 40];
    let mut kinds = [0; 20];
    for (i, &(place, kind)) in stops.iter().enumerate() {
        places[i] = place;
        kinds[i / 2] |= if i % 2 == 0 { kind << 4 } else { kind };
    }
    let mut data = text![[0; 100], words(&places), kinds];
    if version == Version::V51 {
        data.extend(words(&[0, margin.unwrap_or(0xffff)]));
    }
    group(0xd0, 4, &data)
}

pub fn top_bottom(top: u16, bottom: u16) -> Vec<u8> {
    group(0xd0, 5, &words(&[0, 0, top, bottom]))
}

/// 0 left, 1 full, 2 in the middle, 3 right.
pub fn justify(how: u8) -> Vec<u8> {
    group(0xd0, 6, &[0, how])
}

pub fn suppress(what: u8) -> Vec<u8> {
    group(0xd0, 7, &[0, what])
}

pub fn number_at(place: u8) -> Vec<u8> {
    group(0xd0, 8, &[0, 0, 0, place, 0, 0])
}

/// Paper, by its width and its height.
pub fn paper(width: u16, height: u16) -> Vec<u8> {
    group(0xd0, 11, &text![[0; 95], [0; 47], words(&[height, width]), [0; 97]])
}

pub fn color(rgb: [u8; 3]) -> Vec<u8> {
    group(0xd1, 0, &text![[0; 3], rgb])
}

/// Columns, each by its left and its right edge. `kind` 0 for those of a newspaper, 0x40 for parallel ones, 0x80 for parallel ones
/// that are kept on a page.
pub fn columns(kind: u8, edges: &[[u16; 2]]) -> Vec<u8> {
    let mut places = edges.as_flattened().to_vec();
    places.resize(48, 0);
    group(0xd2, 1, &text![[0; 97], [kind | edges.len() as u8], words(&places)])
}

/// The number that this page gets.
pub fn page_number(number: u16) -> Vec<u8> {
    group(0xd3, 4, &text![words(&[0, number]), [0, 0]])
}

pub fn odd_page(is_odd: bool) -> Vec<u8> {
    group(0xd3, 7, &[0, 0, u8::from(is_odd)])
}

/// Header A and B are 0 and 1, footer A and B 2 and 3. On all pages is 1, on odd ones 2, on even ones 4.
pub fn band(which: u8, pages: u8, height: u16, inside: &[u8]) -> Vec<u8> {
    group(0xd5, which, &text![[0; 7], [pages], words(&[height, 0, 0, 0, 0]), inside])
}

/// A band that ends here.
pub fn no_band(which: u8) -> Vec<u8> {
    group(0xd5, which, &[0; 14])
}

/// A footnote, that goes on on so many further pages.
pub fn footnote(more_pages: u8, inside: &[u8]) -> Vec<u8> {
    let lines = vec![0; 2 * (usize::from(more_pages) + 1)];
    group(0xd6, 0, &text![[0, 1, 0, more_pages], lines, [0; 9], inside])
}

pub fn endnote(inside: &[u8]) -> Vec<u8> {
    group(0xd6, 1, &text![[0, 1, 0], [0; 4], inside])
}

/// What a box is made of.
#[derive(Clone, Copy, Default)]
pub struct Boxed<'a> {
    /// 0 beside a paragraph, 1 on the page, 2 in the line.
    pub place: u8,
    pub size: [u16; 2],
    /// 16 for text, 8 for a formula, 128 for a picture.
    pub kind: u8,
    pub picture: u16,
    pub caption: &'a [u8],
    pub text: &'a [u8],
}

pub fn a_box(which: u8, what: Boxed<'_>) -> Vec<u8> {
    let mut head = vec![0; 117];
    head[2] = what.place;
    head[4..8].copy_from_slice(&words(&what.size));
    head[48] = what.kind;
    head[109..111].copy_from_slice(&words(&[what.picture]));
    head[115..117].copy_from_slice(&words(&[what.caption.len() as u16]));
    group(0xda, which, &text![head, what.caption, what.text])
}

/// A table that is defined, after one with two columns. Each column has a width, attributes and a place for its text.
#[derive(Clone, Copy)]
pub struct Defined<'a> {
    pub place: u8,
    pub shade: u8,
    pub left: u16,
    /// At the left, at the right, above and below.
    pub padding: [u16; 4],
    pub headings: u16,
    pub columns: &'a [(u16, u16, u8)],
}

impl Default for Defined<'_> {
    fn default() -> Self {
        Defined { place: 0, shade: 0, left: 1200, padding: [100, 100, 0, 0], headings: 0, columns: &[] }
    }
}

pub fn define_table(what: Defined<'_>) -> Vec<u8> {
    let count = what.columns.len() as u16;
    let old = text![[0, 0], words(&[2]), [0; 20], [0; 5 * 2]];
    let head = text![
        [what.place, what.shade],
        words(&[count, 1, what.left]),
        words(&what.padding),
        words(&[what.headings, 0, 0, 0]),
    ];
    let widths: Vec<_> = what.columns.iter().map(|column| column.0).collect();
    let attributes: Vec<_> = what.columns.iter().map(|column| column.1).collect();
    let places: Vec<_> = what.columns.iter().map(|column| column.2).collect();
    group(0xd2, 11, &text![old, head, words(&widths), words(&attributes), places, [0, 0]])
}

/// The data of a row: how high it is, or 0 for as high as its text, and the lines around its cells as the file has them.
pub fn row_data(height: u16, borders: &[u16]) -> Vec<u8> {
    let flags = if height == 0 { 3 } else { 1 };
    // Before it stands a row with a line around each of two cells.
    let old = text![[3], words(&[250]), [0x84], words(&[0x8002, 0x0909])];
    text![old, [flags], words(&[height]), [0x80 | (2 * borders.len()) as u8], words(borders), [0, 0]]
}

pub fn row(height: u16, borders: &[u16]) -> Vec<u8> {
    group(0xdc, 1, &row_data(height, borders))
}

/// A cell in this column, as the table says.
pub fn cell(column: u8) -> Vec<u8> {
    cell_of(0, column, 1, 1, 0, 0)
}

/// A cell, with its flags, first column, how many columns and rows it has, and attributes and a place for its text.
pub fn cell_of(flags: u8, column: u8, span: u8, rows: u8, attributes: u16, place: u8) -> Vec<u8> {
    group(0xdc, 0, &text![[flags, column, span, rows], [0; 4], words(&[attributes]), [place]])
}

pub fn table_off() -> Vec<u8> {
    group(0xdc, 2, &text![[3], words(&[250]), [0x80], [0; 9]])
}

/// A style that starts, with its codes in the text as they come after it.
pub fn style_on(name: &str, inside: &[u8]) -> Vec<u8> {
    text![group(0xdb, 0, &text![[0; 9], [1, 0, 0], name, [0]]), inside, group(0xdb, 3, &[0])]
}

pub fn style_off(name: &str, inside: &[u8]) -> Vec<u8> {
    text![group(0xdb, 1, &text![[0; 15], [1, 0, 0], name, [0]]), inside, group(0xdb, 3, &[0])]
}

/// A font in the list of a file.
#[derive(Clone, Copy)]
pub struct Font {
    pub name: &'static str,
    /// In 3600ths of an inch.
    pub size: u16,
    /// How wide a letter is.
    pub width: u16,
    /// 8 italic, 16 letters of different widths, 0x40 normal and 0x80 bold.
    pub flags: u8,
    pub check: u16,
    pub family: u8,
    pub for_attributes: [u8; 16],
}

pub const TIMES: Font = Font {
    name: "Times",
    size: 600,
    width: 80,
    flags: 0x50,
    check: 0x1234,
    family: 7,
    for_attributes: [0xff; 16],
};

/// The packets with fonts, as WordPerfect 5.0 and 5.1 each have them.
pub fn font_packets(fonts: &[Font], version: Version) -> Vec<Packet<'static>> {
    let (mut names, mut list) = (Vec::new(), Vec::new());
    for font in fonts {
        let mut one = [0; 86];
        let mut put = |at: usize, word: u16| one[at..at + 2].copy_from_slice(&word.to_le_bytes());
        put(18, names.len() as u16);
        let about = if version == Version::V50 { 26 } else { 23 };
        put(about, font.size);
        put(about + 2, font.width);
        put(if version == Version::V50 { 22 } else { about + 24 }, font.size);
        put(if version == Version::V50 { 24 } else { 21 }, font.check);
        (one[about + 15], one[about + 16]) = (font.flags, font.family);
        one[50..66].copy_from_slice(&font.for_attributes);
        list.extend(one);
        names.extend(text![font.name, [0]]);
    }
    vec![packet(7, names), packet(if version == Version::V50 { 2 } else { 15 }, list)]
}

/// The code for a font: a place in the list with the check number that has to be there, and how the font looks. WordPerfect 5.0 leaves
/// the size at the end zero.
pub fn font(number: u8, font: Font, version: Version) -> Vec<u8> {
    let mut about = [0; 24];
    about[..2].copy_from_slice(&font.size.to_le_bytes());
    about[2..4].copy_from_slice(&font.width.to_le_bytes());
    (about[15], about[16]) = (font.flags, font.family);
    let size = if version == Version::V50 { 0 } else { font.size };
    group(0xd1, 1, &text![[0], about, [number], words(&[font.check, size]), [font.flags]])
}

pub fn packet(kind: u16, data: Vec<u8>) -> Packet<'static> {
    Packet { kind, data: data.into() }
}

pub fn file(
    packets: Vec<Packet<'static>>,
    pictures: &[&'static [u8]],
    text: Vec<u8>,
    version: Version,
) -> Vec<u8> {
    let pictures = pictures.iter().map(|&picture| picture.into()).collect();
    let parts = Parts { packets, pictures, text: text.into(), damaged: 0 };
    File::from_parts(&parts, version).expect("a file").to_bytes()
}

/// A file with something of nearly all there is.
pub fn everything(version: Version) -> Vec<u8> {
    let small = Font { name: "Times Small", size: 400, check: 0x99, ..TIMES };
    let times = Font { for_attributes: [1; 16], ..TIMES };
    let mut packets = font_packets(&[times, small], version);
    packets.push(packet(1, text!["12-27-26\0", "Title\0", "Subject\0", "Author\0", "Typist\0", "Remarks\0"]));
    packets.push(packet(3, text![margins(1500, 1200), justify(0), number_at(6)]));
    let table =
        Defined { headings: 1, shade: 20, columns: &[(2000, 0, 0), (3000, 0x1000, 2)], ..Defined::default() };
    let even = text!["Even", flush_right(), PAGE_NUMBER];
    let pages = text![
        text![band(0, 1, 200, b"Header"), band(3, 4, 200, &even), center(), "Title", END_CENTER, HRT],
        text![
            on(BOLD),
            "Bold",
            off(BOLD),
            " and ",
            on(FINE),
            "fine",
            off(FINE),
            SRT,
            "words.",
            footnote(0, b"Note")
        ],
        text![
            HRT,
            ruler(&[(1800, 0), (6000, 7)], Some(1200), version),
            "a",
            tab(1800),
            "b",
            jump(0x50, 6000),
            "1.5"
        ],
        text![HRT, indent(1800, None), margin_release(1200), "1.", tab(1800), "Hanging", SRT, "text", HRT],
        text![block(true), "Together", HRT, block(false), HPG, suppress(5), page_number(9), "Other page"],
        text![font(1, small, version), endnote(b"End"), HRT],
    ];
    let tables = text![
        text![
            define_table(table),
            row(0, &[0x8002, 0x4909]),
            cell(0),
            "Head",
            cell(1),
            "2",
            row(400, &[1, 2])
        ],
        text![cell_of(0, 0, 2, 1, 0, 0), "Wide", table_off(), HRT],
        text![columns(0x40, &[[1200, 4000], [4400, 9000]]), COLUMNS_ON, "left", HPG, "right", COLUMNS_OFF],
        text![columns(0, &[[1200, 4800], [5400, 9000]]), COLUMNS_ON, "one", HPG, "two", HRT, COLUMNS_OFF],
    ];
    let picture = Boxed { kind: 128, size: [1200, 600], caption: b"Caption", ..Boxed::default() };
    let boxed = Boxed { place: 2, kind: 16, size: [2400, 600], text: b"Boxed", ..Boxed::default() };
    let rest = text![
        text![a_box(0, picture), a_box(2, boxed)],
        text![style_on("Emphasis", &on(ITALIC)), "style", style_off("Emphasis", &off(ITALIC)), HRT],
        text![group(0xd8, 0, b"3 1, 4"), " ", group(0xd8, 1, &text![[0; 17], "1."])],
        text![paper(13_200, 10_200), HPG, "Landscape"],
    ];
    file(packets, &[b"\x01\x02picture"], text![pages, tables, rest], version)
}
