//! Files as ChiWriter makes them.
#![allow(dead_code, reason = "not every test needs all of it")]

/// A file of version 3 with these fonts by their keys, numbers of the page, and the lines of its text.
pub(crate) fn old(fonts: &[(char, &str)], numbers: &[(&str, u32)], text: &[&str]) -> Vec<u8> {
    let mut lines = vec!["\\1cw 3.15".to_owned()];
    lines.extend(fonts.iter().map(|(key, name)| format!("\\U{key}{name}")));
    lines.extend(numbers.iter().map(|(name, number)| format!("\\p{name} {number:4}")));
    lines.extend(text.iter().map(|line| (*line).to_owned()));
    lines.extend(["\\=".into(), "\u{1a}".into()]);
    lines.join("\r\n").into_bytes()
}

/// A file of version 4 with these parts.
pub(crate) fn new(parts: &[&str]) -> Vec<u8> {
    let mut file = String::from(concat!(
        "(CHIWRITER 4.02)\r\n",
        "(FONT 1 STANDARD 3 ITALIC 7 GREEK 8 LINEDRAW 9 MATHI 10 MATHII)\r\n",
        "(DOC (DPI 300)(DPC 30)(LPI 24)(PWID 8.50 in)(PLEN 11.00 in)\r\n",
        "     (LANDSCAPE 0)(TOP 1.00 in)(BOT 1.00 in)(LFT 1.50 in)(RGT 1.00 in)\r\n",
        "     (FNSTART 1)(PGSTART 1)(CODEPAGE 850)(USER Someone !@#$%)\r\n)\r\n",
    ));
    for part in parts {
        file.push_str(part);
        file.push_str("\r\n");
    }
    file.push('\u{1a}');
    file.into_bytes()
}

/// The text of a file of version 4, of paragraphs.
pub(crate) fn main(paragraphs: &[&str]) -> String {
    format!("(MAIN (BLOCK (NPARS {})\r\n{}\r\n))", paragraphs.len(), paragraphs.join("\r\n"))
}

/// A box with a name, columns with their widths, rubber bands, and the text of its cells.
pub(crate) fn grid(name: &str, rows: usize, columns: &[(u32, char)], bands: &str, cells: &[&str]) -> String {
    let columns_said: String = columns.iter().map(|(width, align)| format!(" {width} 1 {align}")).collect();
    let cells: String = cells.iter().map(|cell| format!("(T {cell})")).collect();
    let count = columns.len();
    format!("(BOX (DIM {rows} {count})\r\n(BINFO (NAME {name})(CINFO{columns_said}){bands}){cells})")
}

pub(crate) fn band(name: &str, position: &str, from: usize, to: usize) -> String {
    format!("(RB (NAME {name})(POSITION {position})(EXTENT {from} {to}))")
}
