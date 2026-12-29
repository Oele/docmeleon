//! Files made by hand, record by record, as `docs/starwriter.md` has the format.

#![allow(dead_code, reason = "each test has its own part of it")]

use docmeleon_packing::ole::Writer;

/// A record: its letter, its length with these four bytes, and what is in it.
pub(crate) fn record(kind: u8, body: &[u8]) -> Vec<u8> {
    let head = (body.len() as u32 + 4) << 8 | u32::from(kind);
    [&head.to_le_bytes()[..], body].concat()
}

/// A record with a part of a fixed length, of which the first byte says how long that is.
pub(crate) fn split(kind: u8, flags: u8, fixed: &[u8], rest: &[u8]) -> Vec<u8> {
    record(kind, &[&[flags | fixed.len() as u8][..], fixed, rest].concat())
}

/// Letters with their length before them.
pub(crate) fn words(text: impl AsRef<[u8]>) -> Vec<u8> {
    let text = text.as_ref();
    [&(text.len() as u16).to_le_bytes()[..], text].concat()
}

pub(crate) fn le16(numbers: &[i32]) -> Vec<u8> {
    numbers.iter().flat_map(|&n| (n as u16).to_le_bytes()).collect()
}

pub(crate) fn le32(numbers: &[i32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// An attribute of a stretch of text, from one letter to another, or of all if it has none.
pub(crate) fn attribute(id: u16, version: u16, range: (Option<u16>, Option<u16>), data: &[u8]) -> Vec<u8> {
    let mut fixed = [id.to_le_bytes(), version.to_le_bytes()].concat();
    let mut flags = 0;
    for (bit, end) in [(0x10, range.0), (0x20, range.1)] {
        if let Some(end) = end {
            flags |= bit;
            fixed.extend(end.to_le_bytes());
        }
    }
    split(b'A', flags, &fixed, data)
}

/// An attribute of all that has it.
pub(crate) fn all(id: u16, data: &[u8]) -> Vec<u8> {
    attribute(id, 0, (None, None), data)
}

/// An attribute of the letters from one to another.
pub(crate) fn range(id: u16, from: u16, to: u16, data: &[u8]) -> Vec<u8> {
    attribute(id, 0, (Some(from), Some(to)), data)
}

/// An attribute of the one letter that stands for it.
pub(crate) fn at(id: u16, place: u16, data: &[u8]) -> Vec<u8> {
    attribute(id, 0, (Some(place), None), data)
}

/// Attributes together.
pub(crate) fn set(attributes: &[Vec<u8>]) -> Vec<u8> {
    record(b'S', &attributes.concat())
}

/// A format of a frame, a line or a box, with its name.
pub(crate) fn format(kind: u8, attributes: &[Vec<u8>]) -> Vec<u8> {
    split(kind, 0x10, &le16(&[-2, -1, 1]), &set(attributes))
}

/// Nodes of a text together.
pub(crate) fn nodes(version: u8, nodes: &[Vec<u8>]) -> Vec<u8> {
    let count = nodes.len() as i32;
    let fixed = if version == 5 { le32(&[count]) } else { le16(&[1, count]) };
    split(b'N', 0, &fixed, &nodes.concat())
}

pub(crate) fn font(name: &str, set: u8) -> Vec<u8> {
    [&[3, 2, set][..], &words(name), &words("")].concat()
}

/// Edges at the left and the right, and where the first line starts from there.
pub(crate) fn beside(left: i32, right: i32, first: i32) -> Vec<u8> {
    le16(&[left + first.min(0), 100, right, 100, first, 100, left])
}

pub(crate) fn above(above: i32, below: i32) -> Vec<u8> {
    le16(&[above, 100, below, 100])
}

/// A size: 0 for one that grows as it likes, 1 for an exact one, 2 for the least.
pub(crate) fn size(kind: u8, width: i32, height: i32) -> Vec<u8> {
    [&[kind][..], &le32(&[width, height])].concat()
}

/// A colour behind something.
pub(crate) fn behind(red: u16, green: u16, blue: u16) -> Vec<u8> {
    let color = |parts: [u16; 3]| le16(&[0x8000, parts[0].into(), parts[1].into(), parts[2].into()]);
    [&[0][..], &color([red, green, blue]), &color([0xffff; 3]), &[1]].concat()
}

/// Lines at sides (0 above, 1 left, 2 right, 3 below), each with its width, and the room within them.
pub(crate) fn borders(room: i32, lines: &[(u8, i32)]) -> Vec<u8> {
    let mut data = le16(&[room]);
    for &(side, width) in lines {
        data.push(side);
        data.extend(le16(&[0, width, 0, 0]));
    }
    data.push(4);
    data
}

/// A level of a numbering: what stands before and behind its number, the kind, the sign, how many levels it shows, and the edges.
pub(crate) fn level(
    around: [&str; 2],
    font: &str,
    (kind, sign, shown): (u8, u8, u8),
    edges: [i32; 2],
) -> Vec<u8> {
    let [before, behind] = around;
    let head = [words(before), words(behind), words(font), words("")].concat();
    let numbers = [&[0, 0, kind, sign, shown, 1, 0, 0][..], &le32(&edges), &[0, 0, 0]].concat();
    record(b'n', &[head, numbers].concat())
}

/// A style: its name, that of the one below and of the one after it, its family, its level and its attributes.
#[derive(Clone)]
pub(crate) struct Style {
    pub(crate) name: &'static str,
    pub(crate) parent: &'static str,
    pub(crate) next: &'static str,
    pub(crate) family: u16,
    pub(crate) level: Option<u8>,
    pub(crate) attributes: Vec<(u16, u16, Vec<u8>)>,
}

/// A style of paragraphs.
pub(crate) fn style(name: &'static str, parent: &'static str, attributes: Vec<(u16, u16, Vec<u8>)>) -> Style {
    Style { name, parent, next: name, family: 2, level: None, attributes }
}

/// A style of pages: its name, the one of the pages after it, where it is used, and what it says of right and of left pages.
#[derive(Clone)]
pub(crate) struct PageStyle {
    pub(crate) name: &'static str,
    pub(crate) next: &'static str,
    pub(crate) uses: u16,
    pub(crate) sides: [Vec<Vec<u8>>; 2],
}

/// All pages, with the same header and footer.
pub(crate) const EVERYWHERE: u16 = 0xc3;

/// A page of 10000 by 15000 with margins of 1000.
pub(crate) fn page(name: &'static str, more: &[Vec<u8>]) -> PageStyle {
    let mut side = vec![
        all(0x5001, &size(1, 10_000, 15_000)),
        all(0x5003, &beside(1000, 1000, 0)),
        all(0x5004, &above(1000, 1000)),
    ];
    side.extend(more.iter().cloned());
    PageStyle { name, next: name, uses: EVERYWHERE, sides: [side.clone(), side] }
}

/// The text of a header or a footer, with its size and the room above and below.
pub(crate) fn band(version: u8, own: (u8, i32), room: [i32; 2], text: &[Vec<u8>]) -> Vec<u8> {
    let [over, under] = room;
    let text = nodes(version, text);
    let format = format(
        b'r',
        &[all(0x5001, &size(own.0, 0, own.1)), all(0x5004, &above(over, under)), all(0x5007, &text)],
    );
    [&[1][..], &format].concat()
}

/// The parts of a file.
#[derive(Clone)]
pub(crate) struct Made {
    /// 3, 4 or 5.
    pub(crate) version: u8,
    /// The number of its set of characters.
    pub(crate) set: u8,
    pub(crate) flags: u16,
    pub(crate) names: Vec<&'static str>,
    pub(crate) defaults: Vec<(u16, u16, Vec<u8>)>,
    pub(crate) styles: Vec<Style>,
    pub(crate) pages: Vec<PageStyle>,
    /// Records before the text.
    pub(crate) before: Vec<Vec<u8>>,
    pub(crate) text: Vec<Vec<u8>>,
    /// Numberings with their names, and the one of headings.
    pub(crate) numberings: Vec<(&'static str, Vec<Vec<u8>>)>,
    pub(crate) headings: Vec<Vec<u8>>,
    /// Title, author, subject, comment, keywords.
    pub(crate) info: Option<[&'static str; 5]>,
    /// Other streams.
    pub(crate) streams: Vec<(&'static str, Vec<u8>)>,
}

impl Made {
    /// A file with a text, and a style of the name "Standard" that says nothing.
    pub(crate) fn new(version: u8, text: Vec<Vec<u8>>) -> Made {
        Made {
            version,
            set: 1,
            flags: 0,
            names: vec!["Standard", "Heading", "Strong", "Other", "First"],
            defaults: Vec::new(),
            styles: vec![style("Standard", "", Vec::new())],
            pages: vec![page("Standard", &[])],
            before: Vec::new(),
            text,
            numberings: Vec::new(),
            headings: Vec::new(),
            info: None,
            streams: Vec::new(),
        }
    }

    fn head(&self) -> Vec<u8> {
        let mut head = format!("SW{}HDR\0", self.version).into_bytes();
        head.push(0x2e);
        head.extend([0, 0]);
        head.extend(self.flags.to_le_bytes());
        head.resize(54, 0);
        head[0x2c] = self.set;
        head
    }

    fn list(&self, names: &[&str]) -> Vec<u8> {
        let mut body = vec![self.set];
        body.extend(le16(&[names.len() as i32]));
        for name in names {
            body.extend(le16(&[-1]));
            body.extend(words(name));
        }
        record(b'!', &body)
    }

    /// The stream with the text.
    pub(crate) fn main(&self) -> Vec<u8> {
        let end = record(b'Z', &[]);
        [self.head(), self.list(&self.names), self.before.concat(), nodes(self.version, &self.text), end]
            .concat()
    }

    /// The kind that the pool has for what the text says with a number.
    fn kind(&self, id: u16) -> i32 {
        let (paragraphs, frames) = if self.version == 3 { (0x1c, 0x24) } else { (0x23, 0x2e) };
        let own = i32::from(id & 0xfff);
        match id >> 12 {
            1 => own + 1,
            4 => own + paragraphs,
            _ => own + frames,
        }
    }

    fn style(&self, own: &Style) -> Vec<u8> {
        let mut out = [own.name, own.parent, own.next].map(words).concat();
        out.extend(le16(&[own.family.into(), 0]));
        out.extend(words(""));
        out.extend([0; 4]);
        out.extend(le16(&[own.attributes.len() as i32]));
        for (id, version, data) in &own.attributes {
            out.extend(le16(&[self.kind(*id), 0, -1, (*version).into()]));
            out.extend(le32(&[data.len() as i32]));
            out.extend(data);
        }
        let behind = [0, 0, own.level.unwrap_or(0xc9)];
        out.extend([0, 0]);
        out.extend(le32(&[3]));
        out.extend(behind);
        out
    }

    /// The stream with the styles, in the form of StarOffice 3.
    fn old_styles(&self) -> Vec<u8> {
        let mut items = vec![0x22, 0x22, 0, 0, 0x44, 0x44];
        let mut lengths = Vec::new();
        for (id, version, data) in &self.defaults {
            items.extend(le16(&[self.kind(*id), 0, (*version).into()]));
            items.extend(data);
            lengths.extend(le32(&[data.len() as i32 + 6]));
        }
        items.extend([0, 0]);
        let mut out = vec![0x11, 0x11, 1, 0, 0, 0];
        out.extend(words("Pool"));
        out.extend(le32(&[items.len() as i32]));
        out.extend(items);
        out.extend([0x33, 0x33]);
        out.extend(le32(&[lengths.len() as i32]));
        out.extend(lengths);
        out.extend([0xee; 4]);
        out.extend(le16(&[0x32, self.set.into(), self.styles.len() as i32]));
        out.extend(self.styles.iter().flat_map(|own| self.style(own)));
        out
    }

    /// The stream with the styles, in the form after that.
    fn new_styles(&self) -> Vec<u8> {
        let mut out = vec![0x11, 0x11, 3, 0, 0, 0, 0, 0, 0, 0];
        let long = |len: usize, low: u32| ((len as u32) << 8 | low).to_le_bytes();
        // A row of parts with a table behind them that says where they start.
        let row = |at: usize, what: i32, parts: &[Vec<u8>]| {
            let mut inside = le16(&[0, what, parts.len() as i32]);
            let mut table = Vec::new();
            let mut from = 14;
            for part in parts {
                table.extend(long(from, 1));
                from += part.len();
            }
            inside.extend(le32(&[(at + from) as i32]));
            inside.extend(parts.concat());
            inside.extend(table);
            [&long(inside.len(), 0)[..], &inside].concat()
        };
        let defaults: Vec<Vec<u8>> = self
            .defaults
            .iter()
            .map(|(id, version, data)| [le16(&[0, self.kind(*id), (*version).into()]), data.clone()].concat())
            .collect();
        let mut inside = [&long(4, 0)[..], &[2, 0, 0, 0]].concat();
        inside.extend(row(out.len() + 4 + 8, 0x50, &defaults));
        out.extend(long(inside.len(), 0));
        out.extend(inside);
        let at = out.len();
        let mut inside = [&long(6, 0)[..], &le16(&[0, 0, self.set.into()])].concat();
        let styles: Vec<Vec<u8>> = self.styles.iter().map(|own| self.style(own)).collect();
        inside.extend(row(at + 4 + 10, 0x40, &styles));
        out.extend(long(inside.len(), 0));
        out.extend(inside);
        out
    }

    fn page_styles(&self) -> Vec<u8> {
        let names = [&self.names[..], &self.pages.iter().map(|own| own.name).collect::<Vec<_>>()].concat();
        let place = |name: &str| names.iter().position(|own| *own == name).map_or(-1, |at| at as i32);
        let page = |own: &PageStyle| {
            let fixed =
                [le16(&[place(own.name), place(own.next), 0]), vec![4], own.uses.to_le_bytes().to_vec()]
                    .concat();
            split(b'p', 0, &fixed, &own.sides.iter().map(|side| set(side)).collect::<Vec<_>>().concat())
        };
        let pages: Vec<Vec<u8>> = self.pages.iter().map(page).collect();
        let pages = split(b'P', 0, &le16(&[pages.len() as i32]), &pages.concat());
        [self.head(), self.list(&names), pages, record(b'Z', &[])].concat()
    }

    fn rules(&self) -> Vec<u8> {
        let names: Vec<&str> = self.numberings.iter().map(|own| own.0).collect();
        let own = |at: i32, levels: &[Vec<u8>]| split(b'R', 0, &le16(&[at, 0]), &rule(levels));
        let all = self.numberings.iter().enumerate().map(|(at, (_, levels))| own(at as i32, levels));
        let mut out = [self.head(), self.list(&names), all.collect::<Vec<_>>().concat()].concat();
        if !self.headings.is_empty() {
            out.extend(split(b'0', 0, &[], &own(-1, &self.headings)));
        }
        out.extend(record(b'Z', &[]));
        out
    }

    fn about(&self) -> Vec<u8> {
        let [title, author, subject, comment, keywords] = self.info.unwrap_or_default();
        let fixed = |text: &str, len: usize| {
            let mut own = words(text);
            own.resize(len, 0);
            own
        };
        let mut out = words("SfxDocumentInfo");
        out.extend([0, 0, 0, self.set, 0, 0, 0]);
        out.extend([author, "", ""].map(|name| fixed(name, 41)).concat());
        out.extend(
            [fixed(title, 65), fixed(subject, 65), fixed(comment, 257), fixed(keywords, 129)].concat(),
        );
        out
    }

    /// All streams.
    pub(crate) fn all(&self) -> Vec<(&'static str, Vec<u8>)> {
        let styles = if self.version == 3 { self.old_styles() } else { self.new_styles() };
        let mut all = vec![
            ("StarWriterDocument", self.main()),
            ("SfxStyleSheets", styles),
            ("SwPageStyleSheets", self.page_styles()),
        ];
        if self.version == 5 {
            all.push(("SwNumRules", self.rules()));
        }
        if self.info.is_some() {
            all.push(("SfxDocumentInfo", self.about()));
        }
        all.extend(self.streams.iter().cloned());
        all
    }

    /// The bytes of the file.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut ole = Writer::new([7; 16]);
        for (name, data) in self.all() {
            ole.add(name, data);
        }
        ole.finish().unwrap()
    }
}

/// How many levels there are, their numbers, and what they are.
pub(crate) fn rule(levels: &[Vec<u8>]) -> Vec<u8> {
    let numbers: Vec<u8> = (0..levels.len() as u8).collect();
    [&[levels.len() as u8][..], &numbers, &levels.concat()].concat()
}

/// A paragraph with the style that has this place among the names.
pub(crate) fn paragraph(style: i32, text: impl AsRef<[u8]>, records: &[Vec<u8>]) -> Vec<u8> {
    split(b'T', 0, &le16(&[style, -2]), &[words(text), records.concat()].concat())
}

/// A paragraph of the style "Standard" that says nothing of its own.
pub(crate) fn plain(text: &str) -> Vec<u8> {
    paragraph(0, text, &[])
}

/// A paragraph with a level: with a number, or without one but in a list.
pub(crate) fn item(style: i32, level: u8, text: &str, records: &[Vec<u8>]) -> Vec<u8> {
    let fixed = [&le16(&[style])[..], &[level]].concat();
    split(b'T', 0x10, &fixed, &[words(text), records.concat()].concat())
}
