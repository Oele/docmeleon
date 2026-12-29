//! Makes files by hand, after what was found in those of the programs.
#![allow(dead_code)]

/// Numbers of two bytes.
pub(crate) fn words(words: &[u16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

pub(crate) fn longs(longs: &[u32]) -> Vec<u8> {
    longs.iter().flat_map(|long| long.to_be_bytes()).collect()
}

/// Bytes with their number before them.
pub(crate) fn sized(data: &[u8]) -> Vec<u8> {
    [&(data.len() as u32).to_be_bytes()[..], data].concat()
}

/// Items of one size, with something before them.
pub(crate) fn list(extra: &[u8], size: usize, items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = words(&[items.len() as u16, 0xffff, 0, size as u16, extra.len() as u16, 0]);
    out.extend(extra);
    for item in items {
        out.extend(room(item.clone(), size));
    }
    sized(&out)
}

/// Fills up with zeros.
pub(crate) fn room(mut data: Vec<u8>, size: usize) -> Vec<u8> {
    assert!(data.len() <= size, "{} is more than {size}", data.len());
    data.resize(size, 0);
    data
}

/// A text with its length before it, in so many bytes.
pub(crate) fn pascal(text: &[u8], size: usize) -> Vec<u8> {
    room([&[text.len() as u8], text].concat(), size)
}

/// Where the first line, the lines, and their ends are, and so on.
#[derive(Clone, Default)]
pub(crate) struct Ruler {
    /// What of it a style says.
    pub(crate) says: u16,
    pub(crate) flags: u16,
    pub(crate) sides: [i16; 3],
    pub(crate) above: u16,
    pub(crate) below: u16,
    pub(crate) tabs: Vec<[u8; 4]>,
}

impl Ruler {
    pub(crate) fn plain() -> Ruler {
        Ruler::default()
    }

    fn item(&self, version: u8) -> Vec<u8> {
        let mut out = if version < 4 { vec![0; 2] } else { vec![0; 6] };
        if version >= 4 {
            out.extend(words(&[self.says, !self.says & 0x1ff, 0, 0]));
        }
        out.extend(words(&[self.flags]));
        out.extend(words(&self.sides.map(|n| n as u16)));
        if version > 1 {
            out.extend(words(&[self.above, self.below]));
        }
        out.extend(words(&[self.tabs.len() as u16]));
        out.extend(self.tabs.concat());
        out
    }
}

/// A look: from which character on, the font, the bits, the size and the colour.
pub(crate) type Look = (u32, u16, u16, u8, u8);

#[derive(Clone, Default)]
pub(crate) struct Text {
    pub(crate) text: Vec<u8>,
    /// From which character on which ruler, and what stands before the paragraph.
    pub(crate) runs: Vec<(u32, u16, u16)>,
    pub(crate) looks: Vec<Look>,
    /// Which character, what it is, the data set, and the form.
    pub(crate) tokens: Vec<(u32, u16, u32)>,
    /// Where each starts, its width, its height, and how much of that is used.
    pub(crate) columns: Vec<(u32, u16, u16, u16)>,
    pub(crate) sections: Vec<Section>,
    /// The number of the data set that it is part of.
    pub(crate) parent: u16,
}

#[derive(Clone, Default)]
pub(crate) struct Section {
    pub(crate) from: u32,
    pub(crate) columns: Vec<(u16, u16)>,
    pub(crate) start: u16,
    pub(crate) first_page: u16,
    pub(crate) is_title: bool,
    pub(crate) goes_on: bool,
    pub(crate) bands: [u32; 4],
}

impl Section {
    fn item(&self) -> Vec<u8> {
        let mut out = room(longs(&[self.from]), 12);
        out.extend(words(&[self.columns.len().max(1) as u16]));
        for which in [0, 1] {
            let all = self.columns.iter().map(|&(width, gap)| if which == 0 { width } else { gap });
            out.extend(room(words(&all.collect::<Vec<_>>()), if which == 0 { 20 } else { 18 }));
        }
        out.extend(words(&[self.start, self.first_page, self.is_title.into()]));
        out.extend([u8::from(self.goes_on), 0, 0, 0]);
        out.extend(longs(&self.bands));
        out
    }
}

/// A text that looks the same everywhere.
pub(crate) fn text(text: &[u8]) -> Text {
    Text { text: text.to_vec(), runs: vec![(0, 0, 0)], looks: vec![(0, 0, 0, 12, 1)], ..Text::default() }
}

/// Which data set, what it is part of, and what is in it.
pub(crate) enum Set {
    Text(Text),
    /// Frames, and the lists after them.
    Frames(Vec<Vec<u8>>, Vec<Vec<u8>>),
    /// The kind, what is before the items, and the lists.
    Other(u8, Vec<u8>, Vec<Vec<u8>>),
}

/// A frame: what it is, the bits, the place in points from the top left corner, its size, and the data set in it.
pub(crate) fn frame(version: u8, kind: u8, flags: u16, at: [i32; 2], size: [i32; 2], set: u16) -> Vec<u8> {
    let mut out = vec![kind, 0];
    out.extend(words(&[flags]));
    let sides = [at[0], at[1], at[0] + size[0], at[1] + size[1]];
    out.extend(longs(&sides.map(|n| (n * 256) as u32)));
    out.resize(if version == 1 { 30 } else { 32 }, 0);
    out.extend(words(&[set]));
    out
}

/// A picture of the Macintosh, with no more in it than what tells it from other things.
pub(crate) fn picture() -> Vec<u8> {
    [&words(&[14, 0, 0, 10, 20])[..], &[0, 0x11, 2, 0xff]].concat()
}

/// How a named style looks, and what of it it says.
pub(crate) struct Style {
    pub(crate) name: &'static [u8],
    pub(crate) parent: u16,
    pub(crate) look: (u16, u16, u8, u8),
    pub(crate) says: u32,
    pub(crate) ruler: Ruler,
}

pub(crate) struct File {
    pub(crate) version: u8,
    pub(crate) sets: Vec<(u16, Set)>,
    pub(crate) rulers: Vec<Ruler>,
    pub(crate) fonts: Vec<(u16, &'static [u8])>,
    pub(crate) styles: Vec<Style>,
    pub(crate) summary: Vec<&'static [u8]>,
    /// The columns of version 2.
    pub(crate) columns: Vec<(u16, u16)>,
    pub(crate) first_page: u16,
    pub(crate) has_table: bool,
}

impl File {
    /// A file with one text, which has the number 1.
    pub(crate) fn new(version: u8, main: Text) -> File {
        File {
            version,
            sets: vec![(1, Set::Text(main))],
            rulers: vec![Ruler::plain()],
            fonts: vec![(20, b"Times"), (3, b"Geneva")],
            styles: Vec::new(),
            summary: Vec::new(),
            columns: Vec::new(),
            first_page: 1,
            has_table: version >= 4,
        }
    }

    fn head(&self) -> Vec<u8> {
        let mut out = [&[self.version, 0, 0, 0], &b"BOBO"[..]].concat();
        out.resize(if self.version >= 5 { 30 } else { 18 }, 0);
        // Paper of 8.5 by 11 inches.
        out.extend(words(&[792, 612, 72, 54, 36, 90]));
        let (first, end) = match self.version {
            1 => (0x4c, 0x114),
            2 => (0x4e, 0x158),
            4 => (0x54, 0x100),
            _ => (0x60, 0x100),
        };
        out.resize(end, 0);
        out[first..first + 2].copy_from_slice(&self.first_page.to_be_bytes());
        if self.version == 2 {
            let count = self.columns.len().max(1);
            out[0x132..0x134].copy_from_slice(&(count as u16).to_be_bytes());
            for (k, (width, gap)) in self.columns.iter().enumerate() {
                out[0x134 + 2 * k..][..2].copy_from_slice(&width.to_be_bytes());
                out[0x146 + 2 * k..][..2].copy_from_slice(&gap.to_be_bytes());
            }
        }
        if self.version < 4 {
            let items: Vec<_> = self.rulers.iter().map(|ruler| ruler.item(self.version)).collect();
            out.extend(list(&[], if self.version == 1 { 92 } else { 96 }, &items));
        }
        out
    }

    fn text(&self, number: u16, text: &Text) -> Vec<u8> {
        let old = self.version < 4;
        let (run, look, token, head, column) = match self.version {
            1 => (6, 10, 32, 48, 24),
            2 => (8, 10, 32, 54, 28),
            4 | 5 => (8, 12, 32, 54, 30),
            _ => (8, 18, 36, 54, 30),
        };
        let columns = if text.columns.is_empty() { vec![(0, 468, 684, 684)] } else { text.columns.clone() };
        let mut out =
            room(words(&[columns.len() as u16, 0, 0, 0, 0, 0, 0x0100, number, 0, text.parent]), head);
        for (from, width, height, used) in columns {
            let item = [longs(&[from]), words(&[width, height]), longs(&[0]), words(&[1, used])].concat();
            out.extend(room(item, column));
        }
        let mut out = sized(&out);
        let runs = text.runs.iter().map(|&(from, ruler, label)| {
            let item = [longs(&[from]), words(&[ruler, label])].concat();
            item[..run].to_vec()
        });
        out.extend(sized(&runs.collect::<Vec<_>>().concat()));
        let looks = text.looks.iter().map(|&(from, font, style, size, color)| {
            let item = [longs(&[from]), words(&[font, style]), vec![size, color]].concat();
            room(item, look)
        });
        out.extend(sized(&looks.collect::<Vec<_>>().concat()));
        let tokens = text
            .tokens
            .iter()
            .map(|&(at, kind, set)| room([longs(&[at]), words(&[kind]), longs(&[set])].concat(), token));
        out.extend(sized(&tokens.collect::<Vec<_>>().concat()));
        // In pieces, the last one with a zero at its end, and with room behind each.
        let all = [&text.text[..], &[0]].concat();
        let pieces: Vec<&[u8]> = all.chunks(100).collect();
        let entry = |(k, piece): (usize, &&[u8])| {
            [longs(&[100 * k as u32]), words(&[piece.len() as u16]), longs(&[0])].concat()
        };
        out.extend(sized(&pieces.iter().enumerate().map(entry).collect::<Vec<_>>().concat()));
        pieces.iter().for_each(|piece| out.extend(sized(&room(piece.to_vec(), 128))));
        if self.version > 1 {
            // Version 2 has the list without anything in it.
            let mut sections: Vec<_> = text.sections.iter().filter(|_| !old).map(Section::item).collect();
            if !old && sections.is_empty() {
                sections.push(Section::default().item());
            }
            out.extend(list(&[], if old { 0 } else { 78 }, &sections));
        }
        out
    }

    /// The styles: one without a name for each ruler, and then those with one.
    fn all_styles(&self) -> Vec<u8> {
        let named = self.styles.iter().map(|style| &style.ruler);
        let rulers: Vec<_> = self.rulers.iter().chain(named).map(|ruler| ruler.item(self.version)).collect();
        // The first is what all others are based on.
        let style = |parent: u16, number: u16, name: u16| {
            words(&[0xffff, 0, 1, number, number, 1, 0, 0xffff, parent, number, 0, 0, number, name])
        };
        let mut styles: Vec<_> = (0..self.rulers.len() as u16).map(|k| style(0xffff, k, 0xffff)).collect();
        let mut looks = vec![room(vec![], 20); self.rulers.len()];
        for (k, one) in self.styles.iter().enumerate() {
            styles.push(style(one.parent, styles.len() as u16, k as u16));
            let (font, bits, size, color) = one.look;
            let says = [(one.says >> 16) as u16, one.says as u16];
            let mut look = room(words(&[0xffff, 0, 1, says[0], says[1]]), 14);
            look.extend(words(&[font, bits]));
            look.extend([size, color]);
            looks.push(look);
        }
        let named = |name: &[u8; 4], size: usize, items: &[Vec<u8>]| {
            list(&[&name[..], &[0; 6]].concat(), size, items)
        };
        let numbers: Vec<_> = (0..styles.len() as u16).map(|k| words(&[k])).collect();
        let names: Vec<_> =
            self.styles.iter().map(|style| [vec![0, 0], pascal(style.name, 32)].concat()).collect();
        let fonts: Vec<_> = self
            .fonts
            .iter()
            .map(|(number, name)| [words(&[*number, 2]), pascal(name, 64)].concat())
            .collect();
        [
            named(b"STYL", 28, &styles),
            named(b"HASH", 6, &[]),
            named(b"CHAR", 20, &looks),
            named(b"RULR", 108, &rulers),
            named(b"LKUP", 2, &numbers),
            named(b"NAME", 36, &names),
            sized(&[]),
            list(&[&b"FNTM"[..], &[0; 6]].concat(), 68, &fonts),
        ]
        .concat()
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut out = self.head();
        for (number, set) in &self.sets {
            out.extend(b"DSET");
            match set {
                Set::Text(text) => out.extend(self.text(*number, text)),
                Set::Frames(frames, lists) => {
                    let size = match self.version {
                        1 => 38,
                        2 => 40,
                        4 | 5 => 46,
                        _ => 50,
                    };
                    out.extend(list(&room(words(&[0, *number]), 72), size, frames));
                    lists.iter().for_each(|list| out.extend(sized(list)));
                }
                Set::Other(kind, extra, lists) => {
                    let head = [&[*kind, 0], &number.to_be_bytes()[..]].concat();
                    out.extend(list(&[&head, extra.get(4..).unwrap_or_default()].concat(), 1, &[]));
                    lists.iter().for_each(|list| out.extend(sized(list)));
                }
            }
        }
        let mut table = Vec::new();
        let mut part = |out: &mut Vec<u8>, name: &[u8; 4], data: Vec<u8>| {
            table.extend(name);
            table.extend((out.len() as u32).to_be_bytes());
            out.extend(name);
            out.extend(data);
        };
        if self.version == 2 {
            let item =
                |&(number, name): &(u16, &[u8])| [words(&[number, number, 0, 0]), pascal(name, 64)].concat();
            part(&mut out, b"FNTM", list(&[], 72, &self.fonts.iter().map(item).collect::<Vec<_>>()));
        }
        let summary: Vec<_> = self.summary.iter().map(|text| sized(&pascal(text, text.len() + 1))).collect();
        part(&mut out, b"DSUM", sized(&summary.concat()));
        if self.version >= 4 {
            let styles = self.all_styles();
            let before = if self.version == 4 { vec![] } else { longs(&[styles.len() as u32, 0]) };
            part(&mut out, b"STYL", [before, styles].concat());
        }
        if self.has_table {
            let at = out.len() as u32;
            out.extend(b"ETBL");
            out.extend(sized(&table));
            out.extend(b"ETBL");
            out.extend(at.to_be_bytes());
            out.extend([
                0xff, 0xfe, 0xfd, 0xfc, 0xfb, 0xfa, 0xf9, 0xf8, 0xf0, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6,
                0xf7,
            ]);
        }
        out
    }
}
