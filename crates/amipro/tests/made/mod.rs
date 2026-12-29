//! Files made by hand, section by section, as `docs/amipro.md` has the format.

#![allow(dead_code, reason = "each test has its own part of it")]

use std::fmt::Display;

/// The parts of a file.
#[derive(Clone)]
pub(crate) struct Made {
    pub(crate) version: u8,
    /// The end of a line.
    pub(crate) line_end: &'static str,
    /// The sections between the version and the styles.
    pub(crate) head: Vec<String>,
    pub(crate) styles: Vec<Style>,
    pub(crate) frames: Vec<String>,
    pub(crate) layouts: Vec<String>,
    /// For each page the number of its last paragraph, and the name of its layout.
    pub(crate) pages: Vec<(usize, &'static str)>,
    /// The text, with its end.
    pub(crate) text: Vec<u8>,
    /// The pictures behind it: the number, the kind, the file and how it looked.
    pub(crate) objects: Vec<(u32, &'static str, Vec<u8>, Vec<u8>)>,
}

/// A section, with its values one tab further in than its name.
pub(crate) fn section<T: Display>(depth: usize, name: &str, values: &[T]) -> String {
    let tabs = "\t".repeat(depth);
    let lines = values.iter().map(|value| format!("{tabs}\t{value}\n"));
    format!("{tabs}[{name}]\n") + &lines.collect::<String>()
}

/// A style as its tag has it.
#[derive(Clone)]
pub(crate) struct Style {
    pub(crate) name: &'static str,
    pub(crate) key: u8,
    pub(crate) font: &'static str,
    pub(crate) size: i32,
    pub(crate) color: u32,
    pub(crate) looks: u32,
    /// Options, the unit, and the edge of all lines, of the first and of the others.
    pub(crate) alignment: [i32; 5],
    /// Options, amount, unit, above, below, unit, tightness.
    pub(crate) spacing: [i32; 7],
    pub(crate) breaks: u32,
    /// Options, length, unit, colour, unknown, line above, line below, room above and below, unit.
    pub(crate) lines: [i32; 10],
    /// The number of a sign, the level, the words, the room, the unit, whether no tab comes after them, looks, what makes numbers
    /// begin again.
    pub(crate) leading: (i32, i32, &'static str, [i32; 5]),
    pub(crate) next: &'static str,
    /// Pairs of a kind and a place.
    pub(crate) tabs: Vec<(u32, u32)>,
}

/// A style that says only its name, its font and its size.
pub(crate) fn style(name: &'static str) -> Style {
    Style {
        name,
        key: 0,
        font: "Arial",
        size: 240,
        color: 0,
        looks: 0xc000,
        alignment: [1, 1, 0, 0, 0],
        spacing: [1, 240, 1, 0, 0, 1, 100],
        breaks: 0,
        lines: [8, 0, 1, 0, 1, 1, 1, 0, 0, 1],
        leading: (0, 0, "", [0, 1, 1, 0, 0]),
        next: name,
        tabs: Vec::new(),
    }
}

impl Style {
    fn text(&self) -> String {
        let (sign, level, words, [room, unit, no_tab, looks, again]) = self.leading;
        let leading = [sign.to_string(), level.to_string(), words.into()].into_iter();
        let leading = leading.chain([room, unit, no_tab, looks, again, 0, 0].map(|n| n.to_string()));
        let mut own = vec![self.next.to_owned(), self.tabs.len().to_string()];
        own.extend(self.tabs.iter().flat_map(|(kind, place)| [kind.to_string(), place.to_string()]));
        own.push("0".into());
        [
            section(0, "tag", &[self.name.to_owned(), self.key.to_string()]),
            section(
                1,
                "fnt",
                &[
                    self.font.to_owned(),
                    self.size.to_string(),
                    self.color.to_string(),
                    self.looks.to_string(),
                ],
            ),
            section(1, "algn", &self.alignment),
            section(1, "spc", &self.spacing),
            section(1, "brk", &[self.breaks]),
            section(1, "line", &self.lines),
            section(1, "spec", &leading.collect::<Vec<_>>()),
            section(1, "nfmt", &["24", "1", "0", ",", ".", "$"]),
            own.iter().map(|value| format!("\t{value}\n")).collect(),
        ]
        .concat()
    }
}

/// The left and the right edge of a column, and pairs of a kind and a place for its tab stops.
pub(crate) type Column = ([i32; 2], Vec<(u32, u32)>);

/// How a page is, or a header or a frame: height and width, the margins at the left, the top, the bottom and the right, options,
/// a line, and the columns, each with its edges and its tab stops.
#[derive(Clone)]
pub(crate) struct Sheet {
    pub(crate) size: [i32; 2],
    pub(crate) margins: [i32; 4],
    pub(crate) options: i32,
    pub(crate) columns: Vec<Column>,
}

/// Letter paper with margins of an inch and a tab stop at each half inch.
pub(crate) fn sheet() -> Sheet {
    let tabs = (1..=12).map(|n| (1, 720 * n)).collect();
    Sheet { size: [15840, 12240], margins: [1440; 4], options: 0, columns: vec![([1440, 10800], tabs)] }
}

impl Sheet {
    /// Its section with this name.
    pub(crate) fn text(&self, name: &str) -> String {
        let ([height, width], [left, top, bottom, right]) = (self.size, self.margins);
        let mut values = vec![height, width, 1, left, top, 1, bottom, right, self.options, 1, 0, 1, 1, 0];
        values.push(self.columns.len() as i32);
        for (edges, tabs) in &self.columns {
            values.extend(edges);
            values.push(tabs.len() as i32);
            values.extend(tabs.iter().flat_map(|&(kind, place)| [kind as i32, place as i32]));
        }
        section(1, name, &values)
    }
}

/// A layout of pages: its name, its options, the right pages and the left ones, and headers and footers with their texts.
pub(crate) fn layout(
    name: &str,
    options: u32,
    right: &Sheet,
    left: Option<&Sheet>,
    bands: &[(&str, &str)],
) -> String {
    let mut all = section(0, "lay", &[name.to_owned(), options.to_string()]) + &right.text("rght");
    all += &left.map(|left| left.text("lft")).unwrap_or_default();
    for (band, text) in bands {
        let frame = Sheet { size: [1440, 12240], margins: [1440, 700, 0, 1440], ..sheet() };
        let frame = Sheet { columns: vec![([1440, 10800], vec![(2, 4680), (3, 9360)])], ..frame };
        all += &section::<u8>(1, band, &[]);
        all += &section(
            1,
            "lyfrm",
            &["1", "11200", "0", "0", "12240", "1440", "0", "1", "3", "1 0 0 0", "0", "0", "2"],
        );
        all += &frame.text("frmlay");
        all += &section::<u8>(1, "txt", &[]);
        all += text;
        all += ">\n";
    }
    all
}

/// Bits of a frame.
pub(crate) const FREE: u32 = 0x2000_0000;
pub(crate) const IN_TEXT: u32 = 0x8_0000;

/// A frame on a page, with its edges, its number, and what is in it.
pub(crate) fn frame(page: u32, options: u32, edges: [i32; 4], number: u32, inside: &[String]) -> String {
    let [left, top, right, bottom] = edges.map(|edge| edge.to_string());
    let (page, options, number) = (page.to_string(), options.to_string(), number.to_string());
    let values = [
        &page,
        &options,
        &left,
        &top,
        &right,
        &bottom,
        "0",
        "1",
        "1",
        "1 0 0 0 0 0 0",
        "0",
        "16777215",
        &number,
    ];
    let size = [edges[3] - edges[1], edges[2] - edges[0]];
    let sheet = Sheet { size, margins: [0; 4], options: 0, columns: vec![([0, size[1]], Vec::new())] };
    section(0, "frm", &values) + &sheet.text("frmlay") + &inside.concat()
}

/// A text in a frame.
pub(crate) fn text(text: &str) -> String {
    section::<u8>(1, "txt", &[]) + text + ">\n"
}

/// The picture with this number, so wide and so high.
pub(crate) fn picture(number: u32, [width, height]: [i32; 2]) -> String {
    let name = format!(".X{number}");
    let size = [width.to_string(), (65536 - height).to_string()];
    let values = [&name, ".bmp", &name, "18", "1", "0", "0", &size[0], &size[1], "100", "0"];
    section(1, "isd", &values)
}

/// A table: its first line, the heights and the widths that are not the usual, and its cells, each with its line of numbers, its text
/// if it has any, and that of its formula.
pub(crate) fn table(head: &str, heights: &[&str], widths: &[&str], cells: &[(&str, &str, &str)]) -> String {
    let mut all = section(1, "tbl", &[head]) + &section(2, "h", heights) + &section(2, "w", widths);
    all += &section::<u8>(2, "data", &[]);
    for (numbers, text, formula) in cells {
        all += &format!("\t\t\t{numbers}\n");
        for text in [text, formula] {
            if !text.is_empty() {
                all += &format!("{text}\n\n>\n");
            }
        }
    }
    all + &section::<u8>(2, "e", &[]) + "\t[tble]\n"
}

/// How a picture of black dots looked on the screen.
pub(crate) fn snapshot(width: u16, height: u16) -> Vec<u8> {
    let row = width.div_ceil(16) * 2;
    let mut data = b"SS".to_vec();
    data.extend([width, height, row].iter().flat_map(|n| n.to_le_bytes()));
    data.extend([1, 1]);
    data.extend([96u16, 96, 0, 0].iter().flat_map(|n| n.to_le_bytes()));
    data.resize(18 + usize::from(row) * usize::from(height), 0);
    data
}

impl Made {
    /// A file with one style, one layout and this text, of which the end is put behind it.
    pub(crate) fn new(text: &str) -> Made {
        Made {
            version: 4,
            line_end: "\r\n",
            head: vec![section(0, "sty", &[""]), section::<u8>(0, "files", &[])],
            styles: vec![Style { key: 2, ..style("Body Text") }],
            frames: Vec::new(),
            layouts: vec![layout("Standard", 0x200, &sheet(), None, &[])],
            pages: vec![(usize::MAX, "Standard")],
            text: format!("{text}\n\n>\n").into_bytes(),
            objects: Vec::new(),
        }
    }

    /// The file.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut head = section(0, "ver", &[self.version]);
        head.extend(self.head.iter().map(String::as_str));
        head.extend(self.styles.iter().map(Style::text));
        head.extend(self.frames.iter().map(String::as_str));
        head.extend(self.layouts.iter().map(String::as_str));
        let pages = self.pages.iter().map(|(last, name)| {
            let last = if *last == usize::MAX { 1 } else { *last };
            format!("{last} 0 5 1025 0 0 0 65535 65535 {name}\t65535 0 0\t0 0 0")
        });
        let pages: Vec<_> = [self.pages.len().to_string()].into_iter().chain(pages).collect();
        head += &(section::<u8>(0, "elay", &[])
            + &section(0, "l1", &[0])
            + &section(0, "pg", &pages)
            + "[edoc]\n");
        let mut data = Vec::new();
        for byte in head.bytes().chain(self.text.iter().copied()) {
            match byte {
                b'\n' => data.extend(self.line_end.bytes()),
                byte => data.push(byte),
            }
        }
        let mut list = format!("[Embedded]{}", self.line_end);
        for (number, kind, file, shown) in &self.objects {
            let start = data.len();
            data.extend(file);
            data.extend(shown);
            let shown_at = start + file.len();
            list += &format!(
                "{number} {kind} {start} {} {shown_at} {} {}",
                file.len(),
                shown.len(),
                self.line_end
            );
        }
        let at = data.len();
        data.extend(list.bytes());
        data.extend(format!("{at:08}{}", self.line_end).bytes());
        data
    }
}
