//! Text in a picture of version 2: that of WordPerfect 6, with its codes.

use docmeleon_packing::wordperfect::{Version, text_of};

use crate::bytes::Bytes;
use crate::draw::{Looks, Paint, Run};
use crate::image::BLACK;

/// How many of the units of text go in an inch.
const PER_INCH: f64 = 3600.0;
/// What text begins with if nothing says so: twelve points.
const SIZE: f64 = 1.0 / 6.0;

/// One line, and which side of its place it keeps to.
#[derive(Clone, Debug)]
pub(super) struct Line {
    pub(super) runs: Vec<Run>,
    /// `start`, `middle` or `end`.
    pub(super) anchor: &'static str,
    /// How high its largest letters are; those of an empty one count too.
    pub(super) size: f64,
}

/// Reads the text of a line or a block, its sizes in inches. The second is how many characters or codes were not understood.
pub(super) fn lines(text: &[u8]) -> (Vec<Line>, usize) {
    let mut reader = Reader {
        looks: Looks::plain("Helvetica", SIZE),
        on: 0,
        lines: vec![Line { runs: Vec::new(), anchor: "start", size: 0.0 }],
        anchor: "start",
        lost: 0,
    };
    let mut bytes = Bytes::new(text);
    while let Some(code) = bytes.byte() {
        let start = bytes.at - 1;
        match code {
            0x21..=0x7e => reader.put(char::from(code)),
            0x20 | 0x80 | 0x81 => reader.put(' '),
            0x83 | 0x84 => reader.put('-'),
            // Ends of lines, whoever made them.
            0xb9 | 0xbc | 0xcc | 0xcf => reader.end_line(),
            0xd0..=0xef => {
                let len = bytes.byte().and_then(|_| bytes.little()).map_or(0, usize::from);
                let whole = text.get(start..start + len.max(5));
                match whole.filter(|whole| whole.last() == Some(&code)) {
                    Some(whole) => {
                        bytes.at = start + whole.len();
                        reader.group(whole);
                    }
                    None => {
                        bytes.at = start + 1;
                        reader.lost += 1;
                    }
                }
            }
            0xf0..=0xfe => {
                const LENGTHS: [usize; 15] = [4, 5, 3, 3, 3, 3, 4, 4, 4, 5, 5, 6, 6, 8, 8];
                let len = LENGTHS[usize::from(code - 0xf0)];
                let Some(whole) = text.get(start..start + len) else { break };
                bytes.at = start + len;
                match (code, whole) {
                    (0xf0, &[_, number, set, _]) => match text_of(set, number, Version::Six) {
                        Some(text) => text.chars().for_each(|c| reader.put(c)),
                        None => reader.lost += 1,
                    },
                    (0xf2, &[_, attribute, _]) => reader.on |= bit(attribute),
                    (0xf3, &[_, attribute, _]) => reader.on &= !bit(attribute),
                    _ => {}
                }
            }
            0x82 | 0x85..=0xce => {}
            _ => reader.lost += 1,
        }
    }
    if reader.lines.last().is_some_and(|line| line.runs.is_empty()) {
        reader.lines.pop();
    }
    (reader.lines, reader.lost)
}

fn bit(attribute: u8) -> u32 {
    1_u32.checked_shl(attribute.into()).unwrap_or(0)
}

const ITALIC: u32 = 1 << 8;
const BOLD: u32 = 1 << 12;
const STRUCK: u32 = 1 << 13;
const UNDERLINED: u32 = 1 << 14 | 1 << 11;

struct Reader {
    looks: Looks,
    /// Attributes, a bit for each.
    on: u32,
    lines: Vec<Line>,
    anchor: &'static str,
    lost: usize,
}

impl Reader {
    fn put(&mut self, c: char) {
        let looks = Looks {
            is_bold: self.looks.is_bold || self.on & BOLD != 0,
            is_italic: self.looks.is_italic || self.on & ITALIC != 0,
            is_struck: self.on & STRUCK != 0,
            is_underlined: self.on & UNDERLINED != 0,
            ..self.looks.clone()
        };
        let anchor = self.anchor;
        let Some(line) = self.lines.last_mut() else { return };
        line.anchor = anchor;
        line.size = line.size.max(looks.size);
        match line.runs.last_mut().filter(|run| run.looks == looks) {
            Some(run) => run.text.push(c),
            None => line.runs.push(Run { text: c.into(), looks }),
        }
    }

    fn end_line(&mut self) {
        let size = self.looks.size;
        if let Some(line) = self.lines.last_mut() {
            line.size = line.size.max(if line.runs.is_empty() { size } else { 0.0 });
        }
        self.lines.push(Line { runs: Vec::new(), anchor: self.anchor, size: 0.0 });
    }

    /// A code with a length: `whole` is all of it.
    fn group(&mut self, whole: &[u8]) {
        let which = whole[1];
        // Its flags, and what they say is there: numbers of packets, which a picture does not have.
        let mut bytes = Bytes { data: &whole[..whole.len() - 1], at: 4 };
        let read = (|| {
            if bytes.byte()? & 0x80 != 0 {
                let count = usize::from(bytes.byte()?);
                bytes.take(2 * count)?;
            }
            let len = usize::from(bytes.little()?);
            Some((bytes.take(len)?, bytes))
        })();
        let Some((data, mut rest)) = read else { return self.lost += 1 };
        match (whole[0], which) {
            // To which side lines keep.
            (0xd3, 5) => {
                self.anchor = match data.first() {
                    Some(2) => "middle",
                    Some(3) => "end",
                    _ => "start",
                };
            }
            // A font: what it is like, and four names.
            (0xd4, 0x1a) => {
                let name = (|| {
                    // One of 22 bytes or, as the description has it, of 24.
                    let at = (rest.at + 22..=rest.at + 24).step_by(2).find(|&at| {
                        let len = Bytes { data: whole, at }.little().map_or(0, usize::from);
                        len > 8 && at + 2 + len + 3 == whole.len()
                    })?;
                    rest.at = at + 2;
                    let mut name = String::new();
                    while let Some(&[number, set]) = rest.take(2) {
                        if [number, set] == [0, 0] {
                            break;
                        }
                        name.push_str(text_of(set, number, Version::Six).unwrap_or(""));
                    }
                    Some(name)
                })();
                let Some(name) = name.filter(|name| !name.is_empty()) else { return };
                let mut name = name.as_str();
                (self.looks.is_bold, self.looks.is_italic) = (false, false);
                // The style is a part of the name.
                while let Some((before, last)) = name.rsplit_once(' ') {
                    match last {
                        "Regular" | "Normal" | "Roman" if last != "Roman" || !before.ends_with("New") => {}
                        "Bold" => self.looks.is_bold = true,
                        "Italic" | "Oblique" => self.looks.is_italic = true,
                        _ => break,
                    }
                    name = before;
                }
                name.clone_into(&mut self.looks.font);
            }
            // Its size, across and up.
            (0xd4, 0x1b) => {
                if let Some(size) = rest.little().and_then(|_| rest.little()).filter(|&size| size > 0) {
                    self.looks.size = f64::from(size) / PER_INCH;
                }
            }
            // The colour with which letters are filled, if it is one.
            (0xe1, 22) => {
                self.looks.fill = match *data {
                    [0, r, g, b, clear] => Paint::Color([r, g, b, 255 - clear]),
                    _ => Paint::Color(BLACK),
                };
            }
            (0xe0, _) => self.put(' '),
            _ => {}
        }
    }
}
