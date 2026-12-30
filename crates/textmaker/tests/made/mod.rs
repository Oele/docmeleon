//! Files made here, laid out as TextMaker's.

#![allow(dead_code, reason = "not every test needs all of it")]

/// The numbers of the versions, in the order of time. The last three have letters of two bytes.
pub(crate) const VERSIONS: [u16; 7] = [0, 81, 3, 8, 19, 21, 23];

/// A paragraph: its letters and codes, the numbers of its format and its section, and what stands in it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Par {
    pub(crate) text: Vec<u16>,
    pub(crate) format: u16,
    pub(crate) section: u16,
    pub(crate) things: Vec<Thing>,
}

/// Something that stands in a paragraph or on a page, at the place that `sides` says: its left edge, its top, its width and height.
#[derive(Clone, Debug)]
pub(crate) struct Thing {
    pub(crate) sides: [u16; 4],
    pub(crate) flags: u16,
    pub(crate) what: What,
}

#[derive(Clone, Debug)]
pub(crate) enum What {
    Text(Vec<Par>),
    Table(Vec<Row>),
    Picture(Vec<u8>),
    Line,
    Box,
    Group(Vec<Thing>),
    Rule,
    Tick(&'static str),
    Choices(Vec<&'static str>),
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) height: u16,
    pub(crate) cells: Vec<Cell>,
}

#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub(crate) look: u16,
    pub(crate) left: u16,
    pub(crate) width: u16,
    pub(crate) story: Option<Vec<Par>>,
}

/// How letters look.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Look {
    pub(crate) font: u16,
    pub(crate) size: i16,
    /// The weight, the line below, and slanted.
    pub(crate) bits: u16,
    pub(crate) color: u16,
    pub(crate) raise: i8,
    pub(crate) scale: u8,
    pub(crate) capitals: u8,
    pub(crate) style: u16,
    pub(crate) language: u16,
    /// For the letters of Asia and for those that go from right to left: the font, the size and the bits.
    pub(crate) others: [[u16; 2]; 2],
    pub(crate) other_bits: u16,
}

pub(crate) const NORMAL: u16 = 4;
pub(crate) const BOLD: u16 = 7;
pub(crate) const UNDERLINED: u16 = 0x10;
pub(crate) const ITALIC: u16 = 0x80;

/// How a paragraph stands.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Stand {
    pub(crate) flags: u16,
    pub(crate) level: u16,
    pub(crate) left: i16,
    pub(crate) right: i16,
    pub(crate) first: i16,
    pub(crate) above: u16,
    pub(crate) below: u16,
    pub(crate) lines: u16,
    pub(crate) style: u16,
    pub(crate) look: u16,
    pub(crate) tabs: u16,
    pub(crate) list: u16,
    pub(crate) borders: u16,
}

/// A style: its name, the one it is based on, the next one, its bits, its format, and which things one for letters says.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Style {
    pub(crate) name: &'static str,
    pub(crate) based_on: u16,
    pub(crate) next: u16,
    pub(crate) bits: u16,
    pub(crate) format: u16,
    pub(crate) parts: u32,
}

/// Something of the wide versions that stands free.
#[derive(Clone, Debug, Default)]
pub(crate) struct Drawing {
    pub(crate) text: Option<Vec<Par>>,
    pub(crate) picture: u32,
    pub(crate) words: &'static str,
    /// The paragraph that it goes with.
    pub(crate) paragraph: Option<i32>,
    pub(crate) page: i32,
    pub(crate) sides: [i32; 4],
}

/// All that is in a file.
#[derive(Clone, Debug)]
pub(crate) struct Made {
    /// The place of the version in the list.
    pub(crate) version: usize,
    pub(crate) fonts: Vec<(&'static str, u8, u8)>,
    pub(crate) looks: Vec<Look>,
    pub(crate) stands: Vec<Stand>,
    pub(crate) letter_styles: Vec<Style>,
    pub(crate) styles: Vec<Style>,
    /// How far usual tabs are apart, and the kinds and places of the others.
    pub(crate) tabs: Vec<(u16, Vec<[u16; 2]>)>,
    pub(crate) lists: Vec<Vec<u16>>,
    pub(crate) borders: Vec<Vec<u16>>,
    pub(crate) cells: Vec<Vec<u16>>,
    pub(crate) colors: Vec<[u8; 4]>,
    pub(crate) sections: Vec<Vec<u16>>,
    pub(crate) text: Vec<Par>,
    /// The first paragraph of each page, and what stands on it in the narrow versions.
    pub(crate) pages: Vec<(u16, Vec<Thing>)>,
    pub(crate) first_is_bare: bool,
    /// What stands on all pages. The wide versions have one frame there.
    pub(crate) masters: Vec<Vec<Thing>>,
    /// The numbers of drawings that stand there too.
    pub(crate) on_masters: Vec<u16>,
    pub(crate) drawings: Vec<Drawing>,
    pub(crate) pictures: Vec<Vec<u8>>,
    pub(crate) info: [&'static str; 5],
    /// Letters of two bytes are packed.
    pub(crate) is_packed: bool,
}

/// A file of a version with nothing in it but one of each kind of format, for text of ten points.
pub(crate) fn made(version: usize) -> Made {
    let looks = Look { size: if version < 5 { 167 } else { 200 }, bits: NORMAL, ..Look::default() };
    Made {
        version,
        fonts: vec![("Times New Roman", 0x12, 0), ("Arial", 0x22, 0), ("Wingdings", 0x02, 2)],
        looks: vec![looks],
        stands: vec![Stand { flags: 0x8004, lines: 100, ..Stand::default() }],
        letter_styles: vec![Style { name: "", ..Style::default() }],
        styles: vec![Style {
            name: "Normal",
            based_on: if version == 6 { 4094 } else { 0 },
            ..Style::default()
        }],
        tabs: vec![(590, Vec::new())],
        lists: vec![vec![1]],
        borders: vec![Vec::new()],
        cells: vec![Vec::new()],
        colors: Vec::new(),
        sections: vec![Vec::new()],
        text: Vec::new(),
        pages: vec![(0, Vec::new())],
        first_is_bare: false,
        masters: Vec::new(),
        on_masters: Vec::new(),
        drawings: Vec::new(),
        pictures: Vec::new(),
        info: [""; 5],
        is_packed: false,
    }
}

/// Text of the narrow versions is in the set of Windows in the West, of which only what is the same in Unicode is used here.
pub(crate) fn letters(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

pub(crate) fn par(text: &str) -> Par {
    Par { text: letters(text), ..Par::default() }
}

impl Made {
    pub(crate) fn is_wide(&self) -> bool {
        self.version >= 4
    }

    /// A code that changes something from there on.
    pub(crate) fn set(&self, what: u16, value: u16) -> Vec<u16> {
        if self.is_wide() {
            vec![1, what, value, 1]
        } else {
            vec![1, what, value & 0xff, value >> 8, 0, 0, 1]
        }
    }

    /// The place of a thing.
    pub(crate) fn object(&self) -> Vec<u16> {
        let mut code = vec![0; if self.is_wide() { 5 } else { 10 }];
        (code[0], *code.last_mut().unwrap()) = (2, 2);
        code
    }

    /// A field with this in it. Its first number is what it is.
    pub(crate) fn field(&self, content: &[u16]) -> Vec<u16> {
        let len = content.len() as u16 - 1;
        let len = if self.is_wide() { vec![len] } else { vec![len & 0xff, len >> 8] };
        [&[3], &len[..], content, &[0xff], &len, &[3]].concat()
    }

    /// A paragraph with a thing between two texts.
    pub(crate) fn with(&self, before: &str, thing: Thing, behind: &str) -> Par {
        let text = [letters(before), self.object(), letters(behind)].concat();
        Par { text, things: vec![thing], ..Par::default() }
    }

    pub(crate) fn file(&self) -> Vec<u8> {
        Writer { made: self, data: Vec::new() }.file()
    }
}

struct Writer<'m> {
    made: &'m Made,
    data: Vec<u8>,
}

/// How many tables there are.
const TABLES: usize = 16;

impl Writer<'_> {
    fn words(&mut self, words: &[u16]) {
        self.data.extend(words.iter().flat_map(|word| word.to_le_bytes()));
    }

    fn long(&mut self, long: u32) {
        self.data.extend(long.to_le_bytes());
    }

    /// Fills up to so many bytes from a place on.
    fn fill(&mut self, from: usize, len: usize) {
        assert!(self.data.len() <= from + len);
        self.data.resize(from + len, 0);
    }

    fn put(&mut self, at: usize, long: usize) {
        self.data[at..at + 4].copy_from_slice(&(long as u32).to_le_bytes());
    }

    fn put_word(&mut self, at: usize, word: u16) {
        self.data[at..at + 2].copy_from_slice(&word.to_le_bytes());
    }

    fn is_wide(&self) -> bool {
        self.made.is_wide()
    }

    fn name(&mut self, name: &str, len: usize) {
        let from = self.data.len();
        if self.is_wide() {
            self.words(&letters(name));
        } else {
            self.data.extend(letters(name).iter().map(|&letter| letter as u8));
        }
        self.fill(from, len);
    }

    fn file(mut self) -> Vec<u8> {
        let made = self.made;
        let (version, v) = (VERSIONS[made.version], made.version);
        self.data.extend([b'M', b'V', 0, 0xff, 0x0c, 0, 0x0e, 0]);
        self.words(&[version, 0]);
        self.data.extend(b"-YA1");
        self.words(&[0, version, TABLES as u16]);
        self.fill(0, 22 + 8 * TABLES);
        let mut list = Vec::new();
        let mut begin = |writer: &Writer<'_>, id: u16, count: usize| {
            list.push((id, count as u16, writer.data.len()));
        };

        begin(&self, 0, made.fonts.len());
        for (name, family, set) in &made.fonts {
            let (from, len) = (self.data.len(), [32, 32, 32, 32, 64, 64, 132][v]);
            self.name(name, len);
            let at = from + len - if self.is_wide() { 4 } else { 2 };
            (self.data[at], self.data[at + 1]) = (*family, *set);
        }
        begin(&self, 1, made.looks.len());
        made.looks.iter().for_each(|look| self.look(look));
        begin(&self, 2, made.stands.len());
        made.stands.iter().for_each(|stand| self.stand(stand));
        for (id, styles) in [(3, &made.letter_styles), (5, &made.styles)] {
            begin(&self, id, styles.len());
            for style in styles {
                self.style(style, id == 3);
            }
        }
        begin(&self, 6, made.tabs.len());
        for (usual, stops) in &made.tabs {
            self.words(&[if stops.is_empty() { 0x8000 } else { stops.len() as u16 }, *usual]);
            self.words(stops.as_flattened());
        }
        let records = [
            (7, &made.lists, [14, 14, 58, 58, 100, 100, 100][v]),
            (8, &made.borders, [54, 56, 70, 70, 70, 70, 70][v]),
            (0x19, &made.cells, if v < 2 { 38 } else { 50 }),
            (0x0c, &made.sections, [22, 22, 24, 24, 94, 100, 100][v]),
        ];
        for (id, records, len) in records {
            begin(&self, id, records.len());
            for record in records {
                let from = self.data.len();
                self.words(record);
                self.fill(from, len);
            }
        }
        begin(&self, 0x1f, made.colors.len() + 1);
        for color in &made.colors {
            self.name("own", if self.is_wide() { 40 } else { 20 });
            self.data.extend(color);
            self.data.extend([0; 5]);
        }
        begin(&self, 0x17, 1);
        self.info();
        begin(&self, 0x0a, 1);
        self.paper();
        begin(&self, 0x0b, made.pages.len());
        for (_, things) in &made.pages {
            if self.is_wide() {
                self.data.extend([0; 28]);
            } else {
                self.on_page(things);
            }
        }
        begin(&self, 4, 1);
        self.story(&made.text, true);
        begin(&self, 0x2a, 1);
        self.drawings();

        assert_eq!(list.len(), TABLES);
        for (at, (id, count, start)) in list.into_iter().enumerate() {
            self.put_word(22 + 8 * at, id);
            self.put_word(24 + 8 * at, count);
            self.put(26 + 8 * at, start);
        }
        self.data
    }

    fn look(&mut self, look: &Look) {
        let from = self.data.len();
        let v = self.made.version;
        let size = look.size as u16;
        match v {
            0 | 1 => {
                self.words(&[0, look.font, size, look.bits, u16::from(look.capitals) << 8]);
                self.data.extend([look.color as u8, 50, 50, look.scale, look.raise as u8, 0]);
            }
            2 => {
                self.words(&[0, look.font, size, look.color, 0, 0, look.bits, u16::from(look.capitals) << 8]);
                self.data.extend([50, 50, look.scale, look.raise as u8, 0]);
            }
            3 => {
                let capitals = u16::from(look.capitals) << 8;
                self.words(&[0, look.font, size, look.color, 0, look.style, look.bits, capitals]);
                self.data.extend([0, 50, 50, look.scale, look.language as u8, look.raise as u8, 0]);
            }
            _ => {
                let [asian, complex] = look.others;
                self.words(&[0, look.font, size, look.color, 0, look.style, look.language, 0]);
                self.words(&[asian[0], asian[1], 0, complex[0], complex[1], 0, 0, 0, look.bits, 0]);
                self.words(&[look.other_bits]);
                self.fill(from, 41);
                self.data.extend([50, 50, look.scale, 0, look.raise as u8]);
            }
        }
        self.fill(from, [16, 16, 21, 23, 48, 48, 48][v]);
    }

    fn stand(&mut self, stand: &Stand) {
        let from = self.data.len();
        let edges = [stand.left as u16, stand.right as u16, stand.first as u16];
        let rest = [stand.above, stand.below, stand.lines, stand.style, stand.look, stand.tabs, stand.list];
        if self.is_wide() {
            self.words(&[stand.flags, 0, stand.level]);
        } else {
            self.words(&[stand.flags, stand.level << 8]);
        }
        self.words(&edges);
        self.words(&rest);
        self.words(&[0, stand.borders]);
        self.fill(from, if self.is_wide() { 40 } else { 28 });
    }

    fn style(&mut self, style: &Style, is_for_letters: bool) {
        let (from, is_wide) = (self.data.len(), self.is_wide());
        self.name(style.name, if is_wide { 508 } else { 24 });
        self.words(&[style.based_on, style.next]);
        if self.made.version == 6 {
            self.words(&[0]);
        }
        if !is_for_letters {
            self.words(&[1072]);
        }
        self.words(&[style.bits]);
        self.words(&[style.format]);
        if is_for_letters {
            self.words(&[0]);
            self.words(if is_wide && self.made.version < 6 { &[0] } else { &[] });
            self.long(style.parts);
        }
        self.fill(
            from,
            match (is_wide, is_for_letters) {
                (true, true) => 524,
                (true, false) => 528,
                (false, true) => 38,
                (false, false) => 42,
            },
        );
    }

    fn info(&mut self) {
        let info = self.made.info;
        if self.made.version == 6 {
            for text in info {
                let text = letters(text);
                self.long(text.len() as u32);
                self.words(&text);
            }
            return;
        }
        for (text, len) in info.into_iter().zip([60, 60, 60, 120, 256]) {
            self.name(text, if self.is_wide() { 2 * len } else { len });
        }
    }

    fn paper(&mut self) {
        let (made, from) = (self.made, self.data.len());
        let v = made.version;
        // A page of 8 by 11 inches with margins of an inch and more.
        let inch = if v < 5 { 1200 } else { 1440 };
        let margins = [inch, inch + 10, inch + 20, inch + 30];
        self.words(&[0, 0, 8 * inch, 11 * inch]);
        self.words(&margins);
        self.words(&[0, 0, made.first_is_bare.into(), 1, made.masters.len() as u16]);
        self.fill(from, 2 * [13, 19, 27, 27, 27, 27, 27][v]);
        for (at, things) in made.masters.iter().enumerate() {
            if !self.is_wide() {
                self.on_page(things);
                continue;
            }
            let drawings: &[u16] = if at == 0 { &made.on_masters } else { &[] };
            self.words(&[0, 0, 0, drawings.len() as u16, 0, if things.is_empty() { 0 } else { 2 }]);
            self.data.extend(vec![0; if v > 4 { 62 } else { 0 }]);
            self.words(drawings);
            things.iter().take(1).for_each(|thing| self.thing(thing));
        }
    }

    fn on_page(&mut self, things: &[Thing]) {
        self.words(&[0, 0, things.len() as u16]);
        self.data.extend(vec![0; if self.made.version == 0 { 4 } else { 6 }]);
        things.iter().for_each(|thing| self.thing(thing));
    }

    fn story(&mut self, pars: &[Par], is_main: bool) {
        let (v, from) = (self.made.version, self.data.len());
        let pages = if is_main { &self.made.pages[..] } else { &[] };
        self.words(&[pars.len() as u16, pages.len() as u16, 0]);
        if v > 0 {
            self.data.extend([0; 10]);
        }
        let mut places = Vec::new();
        for par in pars {
            places.push(self.data.len());
            self.par(par);
        }
        if v > 0 {
            self.put(from + 6, self.data.len());
        }
        for (first, _) in pages {
            let from = self.data.len();
            self.words(&[*first]);
            self.fill(from, [28, 30, 30, 30, 42, 42, 42][v]);
        }
        if is_main && v > 0 {
            self.put(from + 10, self.data.len());
            places.into_iter().for_each(|place| self.long(place as u32));
        }
    }

    fn par(&mut self, par: &Par) {
        let v = self.made.version;
        let is_table = |thing: &Thing| matches!(thing.what, What::Table(_));
        let flags = match (par.things.is_empty(), par.things.iter().any(is_table)) {
            (true, _) => 0,
            (false, false) => 2,
            (false, true) if v < 4 => 3,
            (false, true) => 1,
        };
        let text = self.packed(&par.text);
        // The narrow versions have how a line was on the page: one is enough.
        let lines = u16::from(v < 6 && !par.text.is_empty());
        let units = par.text.len() as u16;
        match v {
            0 => self.words(&[flags, text.len() as u16, lines, par.format, par.section, 0]),
            1..=3 => self.words(&[flags, text.len() as u16, lines, par.format, par.section, 0, 0]),
            4 | 5 => self.words(&[flags, text.len() as u16 / 2, lines, par.format, par.section, 0, 0, units]),
            _ => {
                self.words(&[flags, text.len() as u16 / 2, 0, par.format, par.section, 0, 0]);
                self.words(&[units, 0, 0]);
            }
        }
        self.data.extend(text);
        let line = vec![0x55; 28 * usize::from(lines)];
        if v == 0 {
            self.data.extend(&line);
        }
        par.things.iter().for_each(|thing| self.thing(thing));
        if v > 0 {
            self.data.extend(&line);
        }
    }

    /// The bytes of a text.
    fn packed(&self, text: &[u16]) -> Vec<u8> {
        let plain = || text.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        if !self.is_wide() {
            return text.iter().map(|&unit| unit as u8).collect();
        }
        if !self.made.is_packed || text.is_empty() {
            return plain();
        }
        let mut out = Vec::new();
        let pack = |out: &mut Vec<u8>, unit: u16| match unit {
            ..0x80 => out.push(unit as u8),
            0x80..0x800 => out.extend([0xc0 | (unit >> 6) as u8, 0x80 | (unit & 0x3f) as u8]),
            _ => out.extend([
                0xe0 | (unit >> 12) as u8,
                0x80 | (unit >> 6 & 0x3f) as u8,
                0x80 | (unit & 0x3f) as u8,
            ]),
        };
        let mut at = 0;
        while at < text.len() {
            // All of the last version, and in those before it only what is between codes.
            let len = match text[at] {
                _ if self.made.version == 6 => 0,
                1 => 4,
                2 => 5,
                3 => usize::from(text[at + 1]) + 6,
                _ => 0,
            };
            if len > 0 {
                out.extend(vec![0xff; out.len() % 2]);
                out.extend(text[at..at + len].iter().flat_map(|unit| unit.to_le_bytes()));
            } else {
                pack(&mut out, text[at]);
            }
            at += len.max(1);
        }
        out.extend(vec![0xff; out.len() % 2]);
        // If it is no shorter it is not packed.
        if out.len() / 2 >= text.len() { plain() } else { out }
    }

    fn thing(&mut self, thing: &Thing) {
        let (from, v) = (self.data.len(), self.made.version);
        let (kind, heads) = match thing.what {
            What::Text(_) => (1, [66, 107, 119, 157, 209]),
            What::Table(_) => (2, [24, 27, 27, 65, 117]),
            What::Picture(_) => (3, [84, 99, 115, 153, 0]),
            What::Line => (4, [18, 21, 23, 61, 0]),
            What::Box => (5, [38, 51, 51, 89, 0]),
            What::Group(_) => (7, [0, 37, 37, 75, 0]),
            What::Rule => (9, [0, 37, 37, 75, 127]),
            What::Tick(_) => (10, [0, 0, 0, 0, 121]),
            What::Choices(_) => (11, [0, 31, 31, 69, 0]),
        };
        let head = heads[v.min(4)];
        assert!(head > 0, "version {v} has no {kind}");
        if v > 0 {
            self.data.push(1);
        }
        self.words(&[kind, thing.flags]);
        for side in thing.sides {
            if self.is_wide() && kind != 1 { self.long(side.into()) } else { self.words(&[side]) }
        }
        self.fill(from, head);
        match &thing.what {
            What::Text(story) => self.story(story, false),
            What::Table(rows) => self.table(rows),
            What::Picture(data) => {
                self.put(from + [80, 85, 99, 137][v], data.len());
                self.data.extend(data);
            }
            What::Group(things) => {
                self.put_word(from + head - 12, things.len() as u16);
                things.iter().for_each(|thing| self.thing(thing));
            }
            What::Tick(words) => {
                let words = letters(words);
                self.words(&[words.len() as u16]);
                self.words(&words);
            }
            What::Choices(choices) => {
                let all: String = choices.iter().flat_map(|choice| [choice, "\0"]).collect();
                self.words(&[choices.len() as u16, all.len() as u16]);
                self.data.extend(all.bytes());
            }
            What::Line | What::Box | What::Rule => {}
        }
    }

    fn table(&mut self, rows: &[Row]) {
        let from = self.data.len();
        self.words(&[rows.len() as u16, rows.iter().map(|row| row.cells.len()).sum::<usize>() as u16]);
        if self.is_wide() {
            self.fill(from, 34);
        } else if self.made.version == 0 {
            // Double lines around the table and single ones in it.
            for kind in [2, 2, 2, 2] {
                self.words(&[kind, 12, 0, 0]);
            }
            self.words(&[0, 1, 5, 0, 0, 0]);
        }
        for row in rows {
            let count = row.cells.len() as u16;
            if self.is_wide() {
                self.words(&[count, 0, 0, row.height, 0x20, row.height, 0, 0, 0, 0]);
            } else {
                self.words(&[count, 0, 0, row.height, row.height, 0, 0]);
            }
        }
        for cell in rows.iter().flat_map(|row| &row.cells) {
            let Cell { look, left, width, ref story } = *cell;
            let padding = [40, 41, 42, 43];
            if self.is_wide() {
                self.words(&[look]);
                self.words(&padding);
                self.words(&[0, 0, story.is_some().into(), 0, 0, left, width, 0, 0, 0, 0, 0, 0]);
            } else {
                self.words(&[story.is_some().into(), look, left, width, 0]);
                self.words(&padding);
            }
            if let Some(story) = story {
                self.story(story, false);
            }
        }
    }

    fn drawings(&mut self) {
        let made = self.made;
        self.long(made.drawings.len() as u32);
        if made.drawings.is_empty() {
            return;
        }
        for (at, drawing) in made.drawings.iter().enumerate() {
            let from = self.data.len();
            self.long(0);
            self.words(&[if drawing.text.is_some() { 6 } else { 8 }, at as u16]);
            self.fill(from, 4 + 548);
            if let Some(story) = &drawing.text {
                self.thing(&Thing { sides: [0; 4], flags: 0, what: What::Text(story.clone()) });
            }
            self.put(from, self.data.len() - from - 4);
        }
        let entry = |picture: &Vec<u8>| {
            let own = record(0x6e00, 0xf01e, &[&[7; 17], &picture[..]].concat());
            record(0x62, 0xf007, &[&[0; 36], &own[..]].concat())
        };
        let store: Vec<u8> = made.pictures.iter().flat_map(entry).collect();
        let mut art = record(0x0f, 0xf000, &record(0x0f, 0xf001, &store));
        let mut shapes = shape(1024, &[], b"", &[0; 9]);
        for (at, drawing) in made.drawings.iter().enumerate() {
            let words: Vec<u8> =
                letters(drawing.words).iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect();
            let options = [(0x4000 | 260, drawing.picture), (0x8000 | 192, words.len() as u32)];
            let [x, y, width, height] = drawing.sides;
            let flags = if drawing.paragraph.is_some() { 0x20 } else { 0 };
            let anchor = [drawing.paragraph.unwrap_or(-1), flags, 0, y, width, height, drawing.page, x, y];
            shapes.extend(shape(1025 + at as u32, &options, &words, &anchor));
        }
        art.push(0);
        art.extend(record(0x0f, 0xf002, &record(0x0f, 0xf003, &shapes)));
        self.long(art.len() as u32);
        self.data.extend(art);
    }
}

/// A record of Office Art.
fn record(head: u16, kind: u16, data: &[u8]) -> Vec<u8> {
    let head = [head.to_le_bytes(), kind.to_le_bytes()].concat();
    [&head[..], &(data.len() as u32).to_le_bytes(), data].concat()
}

fn shape(id: u32, options: &[(u16, u32)], long: &[u8], anchor: &[i32]) -> Vec<u8> {
    let option = |&(id, value): &(u16, u32)| [&id.to_le_bytes()[..], &value.to_le_bytes()].concat();
    let options =
        [options.iter().flat_map(option).collect(), long.to_vec(), vec![options.len() as u8]].concat();
    let (count, options) = options.split_last().unwrap();
    let anchor: Vec<u8> = anchor.iter().flat_map(|side| side.to_le_bytes()).collect();
    let inside = [
        record(2, 0xf00a, &[id.to_le_bytes(), [0; 4]].concat()),
        record(u16::from(*count) << 4 | 3, 0xf00b, options),
        record(0, 0xf010, &anchor),
    ];
    record(0x0f, 0xf004, &inside.concat())
}

/// The smallest picture in PNG's format that says how large it is.
pub(crate) fn png() -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend([0, 0, 0, 30, 0, 0, 0, 20, 8, 0, 0, 0, 0]);
    data
}

/// A metafile with the head that says how large it is, and one without.
pub(crate) fn metafile(has_head: bool) -> Vec<u8> {
    let head = [&[0xd7, 0xcd, 0xc6, 0x9a][..], &[0; 18]].concat();
    let own = [1, 0, 9, 0, 0, 3, 12, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0];
    [if has_head { &head[..] } else { &[] }, &own].concat()
}
