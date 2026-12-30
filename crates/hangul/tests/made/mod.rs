//! Makes files of Hangul, of version 3 and of version 5, for the tests. Nothing in it comes from a file of others.
#![allow(dead_code, reason = "each test uses another part")]

use docmeleon_packing::ole::Writer;

pub(crate) fn words(numbers: &[u16]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

pub(crate) fn longs(numbers: &[i32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_le_bytes()).collect()
}

/// Bytes with some others put in at their places.
pub(crate) fn with(mut data: Vec<u8>, parts: &[(usize, &[u8])]) -> Vec<u8> {
    for (at, part) in parts {
        data[*at..at + part.len()].copy_from_slice(part);
    }
    data
}

/// Packs bytes, without making them smaller.
pub(crate) fn pack(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in data.chunks(0xffff) {
        out.push(0);
        out.extend(words(&[part.len() as u16, !(part.len() as u16)]));
        out.extend(part);
    }
    out.extend([1, 0, 0, 0xff, 0xff]);
    out
}

/// A picture: a GIF of so many dots, as far as anyone looks here.
pub(crate) fn gif(width: u16, height: u16) -> Vec<u8> {
    [b"GIF89a", &words(&[width, height])[..], &[0; 6], b";"].concat()
}

pub(crate) mod three {
    //! Version 3.

    use super::{longs, with, words};

    /// The code of a letter: ASCII, or a syllable of three letters of five bits.
    pub(crate) fn code(letter: char) -> u16 {
        const VOWELS: [u16; 21] =
            [3, 4, 5, 6, 7, 10, 11, 12, 13, 14, 15, 18, 19, 20, 21, 22, 23, 26, 27, 28, 29];
        let number = u32::from(letter);
        let Some(syllable) = number.checked_sub(0xac00) else { return number as u16 };
        let (lead, vowel, tail) = (syllable / 588, syllable % 588 / 28, syllable % 28);
        let tail = if tail < 17 { tail + 1 } else { tail + 2 };
        0x8000 | (lead as u16 + 2) << 10 | VOWELS[vowel as usize] << 5 | tail as u16
    }

    /// Letters that have a place of a fixed length.
    pub(crate) fn name(text: &str, length: usize) -> Vec<u8> {
        let bytes = text.chars().flat_map(|letter| match code(letter) {
            code @ 0x80.. => code.to_be_bytes().to_vec(),
            code => vec![code as u8],
        });
        let mut bytes: Vec<u8> = bytes.collect();
        bytes.resize(length, 0);
        bytes
    }

    /// The look of letters: their size in 1/1800 inch, the numbers of their fonts, and what is put in besides.
    pub(crate) fn look(size: u16, font: u8, parts: &[(usize, &[u8])]) -> Vec<u8> {
        let mut look = words(&[size]);
        look.extend([font; 7]);
        look.extend([100; 7]);
        look.resize(31, 0);
        with(look, parts)
    }

    /// How a paragraph stands: to both edges, with 160 percent from line to line, and what is put in besides.
    pub(crate) fn paras(parts: &[(usize, &[u8])]) -> Vec<u8> {
        with(with(vec![0; 187], &[(6, &words(&[160]))]), parts)
    }

    /// A paragraph in the making.
    #[derive(Clone, Debug)]
    pub(crate) struct Para {
        pub(crate) flags: u8,
        pub(crate) style: u8,
        /// None if it stands as the one before it.
        pub(crate) paras: Option<Vec<u8>>,
        /// Looks, and from which letter on they hold.
        pub(crate) looks: Vec<(u16, Vec<u8>)>,
        pub(crate) count: u16,
        pub(crate) special: u32,
        pub(crate) data: Vec<u8>,
    }

    pub(crate) fn para(text: &str) -> Para {
        let paras = Some(paras(&[]));
        let looks = vec![(0, look(250, 0, &[]))];
        Para { flags: 0, style: 0, paras, looks, count: 0, special: 0, data: Vec::new() }.text(text)
    }

    impl Para {
        pub(crate) fn codes(mut self, codes: &[u16]) -> Para {
            self.data.extend(words(codes));
            self.count += codes.len() as u16;
            self
        }

        pub(crate) fn text(self, text: &str) -> Para {
            let codes: Vec<u16> = text.chars().map(code).collect();
            self.codes(&codes)
        }

        pub(crate) fn standing(mut self, parts: &[(usize, &[u8])]) -> Para {
            self.paras = Some(paras(parts));
            self
        }

        /// From here on another look.
        pub(crate) fn look(mut self, size: u16, font: u8, parts: &[(usize, &[u8])]) -> Para {
            if self.count == 0 {
                self.looks.clear();
            }
            self.looks.push((self.count, look(size, font, parts)));
            self
        }

        /// Something that takes the room of so many letters, with its bytes between its code and the same again.
        pub(crate) fn short(mut self, code: u16, length: u16, data: &[u8]) -> Para {
            self.special |= 1 << code;
            self.count += length;
            let mut bytes = data.to_vec();
            bytes.resize(2 * usize::from(length) - 4, 0);
            self.data.extend([&words(&[code]), &bytes[..], &words(&[code])].concat());
            self
        }

        /// Something with its bytes behind it, and then lists of paragraphs.
        pub(crate) fn long(mut self, code: u16, data: &[u8], lists: &[Vec<Para>]) -> Para {
            self.special |= 1 << code;
            self.count += 4;
            self.data.extend(words(&[code]));
            self.data.extend(longs(&[data.len() as i32]));
            self.data.extend(words(&[code]));
            self.data.extend(data);
            lists.iter().for_each(|paras| self.data.extend(list(paras)));
            self
        }

        pub(crate) fn tab(self) -> Para {
            self.short(9, 4, &[])
        }

        /// A table: what its head has besides, and for each cell its place, its look and its text.
        pub(crate) fn table(self, head: &[(usize, &[u8])], cells: &[Cell]) -> Para {
            let count = words(&[cells.len() as u16]);
            let mut data = with(with(vec![0; 84], &[(80, &count)]), head);
            for cell in cells {
                let [x, y, width, height] = cell.place;
                let place = words(&[x, y, width, height]);
                data.extend(with(with(vec![0; 27], &[(4, &place), (20, &cell.lines)]), &cell.more));
            }
            let mut lists: Vec<Vec<Para>> = cells.iter().map(|cell| cell.text.clone()).collect();
            lists.push(Vec::new());
            self.long(10, &data, &lists)
        }

        /// A picture: what its head has besides, and what comes after it.
        pub(crate) fn picture(self, head: &[(usize, &[u8])], more: &[u8], caption: &[Para]) -> Para {
            let length = longs(&[more.len() as i32]);
            let head = with(with(vec![0; 348], &[(0, &length)]), head);
            self.long(11, &[&head, more].concat(), &[caption.to_vec()])
        }

        fn bytes(&self) -> Vec<u8> {
            let count = self.count + 1;
            let mut out = vec![u8::from(self.paras.is_none())];
            out.extend(words(&[count, 1]));
            out.extend([u8::from(self.looks.len() > 1), self.flags]);
            out.extend(longs(&[self.special as i32]));
            out.push(self.style);
            out.extend(&self.looks[0].1);
            out.extend(self.paras.iter().flatten());
            // A line as it was on the screen.
            out.extend([0; 14]);
            if self.looks.len() > 1 {
                for at in 0..count {
                    match self.looks[1..].iter().find(|look| look.0 == at) {
                        Some((_, look)) => {
                            out.push(0);
                            out.extend(look);
                        }
                        None => out.push(1),
                    }
                }
            }
            out.extend(&self.data);
            out.extend(words(&[13]));
            out
        }
    }

    /// A cell: its place, its lines (left, right, above, below), what it has besides, and its text.
    #[derive(Clone, Debug)]
    pub(crate) struct Cell {
        pub(crate) place: [u16; 4],
        pub(crate) lines: [u8; 4],
        pub(crate) more: Vec<(usize, &'static [u8])>,
        pub(crate) text: Vec<Para>,
    }

    pub(crate) fn cell(place: [u16; 4], text: &str) -> Cell {
        Cell { place, lines: [1; 4], more: Vec::new(), text: vec![para(text)] }
    }

    /// Paragraphs and the empty one that ends them.
    pub(crate) fn list(paras: &[Para]) -> Vec<u8> {
        let mut out: Vec<u8> = paras.iter().flat_map(Para::bytes).collect();
        out.extend([0; 43]);
        out
    }

    /// A file in the making.
    #[derive(Clone, Debug)]
    pub(crate) struct Made {
        pub(crate) version: &'static [u8; 4],
        pub(crate) paper: Vec<u8>,
        pub(crate) info: Vec<u8>,
        pub(crate) fonts: Vec<&'static str>,
        /// The name, the look and how it stands.
        pub(crate) styles: Vec<(&'static str, Vec<u8>, Vec<u8>)>,
        pub(crate) paras: Vec<Para>,
        /// What stands behind the text: numbers and bytes.
        pub(crate) tail: Vec<(i32, Vec<u8>)>,
        pub(crate) is_packed: bool,
    }

    /// A file with these paragraphs, on paper of A4.
    pub(crate) fn made(paras: Vec<Para>) -> Made {
        let sizes = words(&[21048, 14880, 1000, 1000, 2000, 2000, 700, 700, 0]);
        Made {
            version: b"3.00",
            paper: with(vec![0; 128], &[(6, &sizes), (98, &words(&[1, 1]))]),
            info: vec![0; 1008],
            fonts: vec!["Batang", "Dotum"],
            styles: vec![("Text", look(250, 0, &[]), self::paras(&[]))],
            paras,
            tail: Vec::new(),
            is_packed: false,
        }
    }

    impl Made {
        pub(crate) fn paper(mut self, parts: &[(usize, &[u8])]) -> Made {
            self.paper = with(self.paper, parts);
            self
        }

        /// The packed part, unpacked.
        pub(crate) fn body(&self) -> Vec<u8> {
            let mut body = Vec::new();
            for _ in 0..7 {
                body.extend(words(&[self.fonts.len() as u16]));
                self.fonts.iter().for_each(|font| body.extend(name(font, 40)));
            }
            body.extend(words(&[self.styles.len() as u16]));
            for (style, look, paras) in &self.styles {
                body.extend([&name(style, 20)[..], look, paras].concat());
            }
            body.extend(list(&self.paras));
            for (kind, data) in &self.tail {
                body.extend(longs(&[*kind, data.len() as i32]));
                body.extend(data);
            }
            body.extend([0; 8]);
            body
        }

        pub(crate) fn file(&self) -> Vec<u8> {
            let mut out = [b"HWP Document File V", &self.version[..], b" \x1a\x01\x02\x03\x04\x05"].concat();
            out.resize(30, 0);
            out.extend(with(self.paper.clone(), &[(124, &[u8::from(self.is_packed)])]));
            out.extend(&self.info);
            let body = self.body();
            out.extend(if self.is_packed { super::pack(&body) } else { body });
            out
        }
    }

    pub(crate) fn file(paras: Vec<Para>) -> Vec<u8> {
        made(paras).file()
    }
}

pub(crate) mod five {
    //! Version 5.

    use super::{Writer, longs, pack, with, words};

    /// A record and those in it.
    #[derive(Clone, Debug)]
    pub(crate) struct Record {
        pub(crate) kind: u16,
        pub(crate) data: Vec<u8>,
        pub(crate) inner: Vec<Record>,
    }

    pub(crate) fn record(kind: u16, data: Vec<u8>, inner: Vec<Record>) -> Record {
        Record { kind, data, inner }
    }

    impl Record {
        fn write(&self, level: u32, out: &mut Vec<u8>) {
            let length = self.data.len() as u32;
            let head = u32::from(self.kind + 16) | level << 10 | length.min(0xfff) << 20;
            out.extend(head.to_le_bytes());
            if length >= 0xfff {
                out.extend(length.to_le_bytes());
            }
            out.extend(&self.data);
            self.inner.iter().for_each(|inner| inner.write(level + 1, out));
        }
    }

    pub(crate) fn stream(records: &[Record]) -> Vec<u8> {
        let mut out = Vec::new();
        records.iter().for_each(|record| record.write(0, &mut out));
        out
    }

    /// Text with its length before it.
    pub(crate) fn text(text: &str) -> Vec<u8> {
        let units: Vec<u16> = text.encode_utf16().collect();
        [words(&[units.len() as u16]), words(&units)].concat()
    }

    /// The four letters of a control, the last one first.
    pub(crate) fn name(name: &str) -> Vec<u8> {
        name.bytes().rev().collect()
    }

    /// The look of letters: their size in hundredths of a point, the number of their fonts, and what is put in besides.
    pub(crate) fn look(size: i32, font: u16, parts: &[(usize, &[u8])]) -> Vec<u8> {
        let mut look = words(&[font; 7]);
        look.extend([100; 7]);
        look.extend([0; 7]);
        look.extend([100; 7]);
        look.extend([0; 7]);
        look.extend(longs(&[size, 0]));
        look.extend([0; 2]);
        look.extend(longs(&[0, 0, -1, 0]));
        look.extend([0; 6]);
        with(look, parts)
    }

    /// How a paragraph stands: to both edges, with 160 percent from line to line, and what is put in besides.
    pub(crate) fn paras(parts: &[(usize, &[u8])]) -> Vec<u8> {
        with(with(vec![0; 54], &[(24, &longs(&[160])), (50, &longs(&[160]))]), parts)
    }

    /// Lines around something: the kind, the width and the colour of each (left, right, above, below), and what is behind it.
    pub(crate) fn fill(lines: [(u8, u8, i32); 4], behind: &[u8]) -> Vec<u8> {
        let mut out = vec![0; 2];
        for (kind, width, color) in lines {
            out.extend([kind, width]);
            out.extend(longs(&[color]));
        }
        out.extend([0; 6]);
        out.extend(if behind.is_empty() { &[0; 8] } else { behind });
        out
    }

    /// One plain colour.
    pub(crate) fn plain(color: i32) -> Vec<u8> {
        longs(&[1, color, 0, -1, 0])
    }

    /// The numbers of a level: how it looks, its text, and what follows.
    pub(crate) fn numbers(levels: &[(u32, &str)], start: u16, starts: &[i32]) -> Vec<u8> {
        let mut out = Vec::new();
        for (shape, format) in levels {
            out.extend(longs(&[(shape << 5) as i32, 50 << 16, -1]));
            out.extend(text(format));
        }
        out.extend(words(&[start]));
        out.extend(longs(starts));
        out
    }

    /// A paragraph in the making.
    #[derive(Clone, Debug, Default)]
    pub(crate) struct Para {
        pub(crate) paras: u16,
        pub(crate) style: u8,
        pub(crate) breaks: u8,
        /// Numbers of looks, and from which place on they hold.
        pub(crate) looks: Vec<[u32; 2]>,
        pub(crate) marks: Vec<[u32; 3]>,
        pub(crate) codes: Vec<u16>,
        pub(crate) controls: Vec<Record>,
    }

    pub(crate) fn para(text: &str) -> Para {
        Para { looks: vec![[0, 0]], ..Para::default() }.text(text)
    }

    impl Para {
        pub(crate) fn text(mut self, text: &str) -> Para {
            self.codes.extend(text.encode_utf16());
            self
        }

        pub(crate) fn standing(mut self, paras: u16) -> Para {
            self.paras = paras;
            self
        }

        /// From here on another look.
        pub(crate) fn look(mut self, number: u32) -> Para {
            let at = self.codes.len() as u32;
            self.looks.retain(|look| look[0] != at);
            self.looks.push([at, number]);
            self
        }

        /// A code that takes the room of eight.
        pub(crate) fn code(mut self, code: u16, inner: &[u16]) -> Para {
            let mut codes = vec![0; 8];
            codes[1..=inner.len()].copy_from_slice(inner);
            (codes[0], codes[7]) = (code, code);
            self.codes.extend(codes);
            self
        }

        /// Something with a record of its own: its code, its four letters, its bytes and the records in it.
        pub(crate) fn control(mut self, code: u16, letters: &str, data: &[u8], inner: Vec<Record>) -> Para {
            self.controls.push(record(55, [&name(letters), data].concat(), inner));
            let id = name(letters);
            let id = [u16::from_le_bytes([id[0], id[1]]), u16::from_le_bytes([id[2], id[3]])];
            self.code(code, &id)
        }

        pub(crate) fn record(&self) -> Record {
            let mut codes = self.codes.clone();
            codes.push(13);
            let mut head = longs(&[codes.len() as i32, 0]);
            head.extend(words(&[self.paras]));
            head.extend([self.style, self.breaks]);
            head.extend([0; 10]);
            let mut inner = vec![record(51, words(&codes), Vec::new())];
            let looks = self.looks.iter().flatten().flat_map(|n| n.to_le_bytes()).collect();
            inner.push(record(52, looks, Vec::new()));
            if !self.marks.is_empty() {
                let marks = self.marks.iter().flatten().flat_map(|n| n.to_le_bytes()).collect();
                inner.push(record(54, marks, Vec::new()));
            }
            inner.extend(self.controls.iter().cloned());
            record(50, head, inner)
        }
    }

    /// The head of a list and its paragraphs, that stand beside each other.
    pub(crate) fn list(head: Vec<u8>, paras: &[Para]) -> Vec<Record> {
        let mut out = vec![record(56, head, Vec::new())];
        out.extend(paras.iter().map(Para::record));
        out
    }

    /// The head of the list of a cell: its column and row, how many it goes over, its size, and its lines.
    pub(crate) fn cell(place: [u16; 4], size: [i32; 2], flags: i32, fill: u16) -> Vec<u8> {
        let mut out = longs(&[1, flags]);
        out.extend(words(&place));
        out.extend(longs(&size));
        out.extend(words(&[10, 20, 30, 40, fill, 0]));
        out
    }

    /// What all objects have: what it is in bits, where it stands, how large it is, and what it shows in words.
    pub(crate) fn object(flags: i32, left: i32, size: [i32; 2], words_of: &str) -> Vec<u8> {
        let mut out = longs(&[flags, 0, left, size[0], size[1], 0, 0, 0, 0, 0]);
        out.extend(text(words_of));
        out
    }

    /// A table: its bits, its rows and columns, and its cells, each with its list.
    pub(crate) fn table(flags: i32, rows: u16, columns: u16, cells: Vec<Vec<Record>>) -> Vec<Record> {
        let mut head = longs(&[flags]);
        head.extend(words(&[rows, columns, 0, 141, 141, 0, 0]));
        head.extend(words(&vec![columns; rows.into()]));
        head.extend(words(&[0, 0]));
        let mut out = vec![record(61, head, Vec::new())];
        out.extend(cells.into_iter().flatten());
        out
    }

    /// A shape: its four letters (twice if nothing is around it), its size, its line and what is behind it, and what is in it.
    pub(crate) fn shape(
        letters: &str,
        is_outer: bool,
        size: [i32; 2],
        tail: &[u8],
        inner: Vec<Record>,
    ) -> Record {
        let mut data = name(letters).repeat(if is_outer { 2 } else { 1 });
        data.extend(longs(&[0, 0, 0, size[0], size[1], size[0], size[1], 0]));
        data.extend([0; 10]);
        data.extend(words(&[1]));
        data.extend([0; 48 * 3]);
        data.extend(tail);
        record(60, data, inner)
    }

    /// A picture: what of it shows (left, above, right, below), and its number.
    pub(crate) fn picture(shown: [i32; 4], number: u16) -> Record {
        let mut data = vec![0; 78];
        data = with(data, &[(44, &longs(&shown)), (71, &words(&[number]))]);
        record(69, data, Vec::new())
    }

    /// A file in the making: what the text refers to, by the kind of record, its sections, and pictures by name.
    #[derive(Clone, Debug)]
    pub(crate) struct Made {
        pub(crate) flags: i32,
        pub(crate) version: i32,
        pub(crate) fonts: Vec<&'static str>,
        pub(crate) info: Vec<(u16, Vec<u8>)>,
        pub(crate) sections: Vec<Vec<Record>>,
        pub(crate) streams: Vec<(&'static str, Vec<u8>)>,
        pub(crate) is_packed: bool,
    }

    /// The control that the first paragraph of a section has: how the pages are.
    pub(crate) fn pages(flags: i32, number: u16, page: &[i32]) -> (Vec<u8>, Vec<Record>) {
        let mut data = longs(&[flags]);
        data.extend(words(&[0, 0, 0]));
        data.extend(longs(&[8000]));
        data.extend(words(&[1, number, 0, 0, 0, 0, 0, 0]));
        let mut page = longs(page);
        page.resize(40, 0);
        (data, vec![record(57, page, Vec::new())])
    }

    pub(crate) const A4: [i32; 9] = [59528, 84188, 8504, 8504, 5668, 4252, 4252, 4252, 0];

    /// A first paragraph with the control for pages of A4.
    pub(crate) fn first(text: &str) -> Para {
        let (data, inner) = pages(0, 0, &A4);
        Para { looks: vec![[0, 0]], ..Para::default() }.control(2, "secd", &data, inner).text(text)
    }

    /// A file with a section of these paragraphs.
    pub(crate) fn made(paras: &[Para]) -> Made {
        Made {
            flags: 0,
            version: 0x0500_0304,
            fonts: vec!["Batang", "Dotum"],
            info: vec![(5, look(1000, 0, &[])), (6, vec![0; 8]), (9, self::paras(&[]))],
            sections: vec![paras.iter().map(Para::record).collect()],
            streams: Vec::new(),
            is_packed: false,
        }
    }

    impl Made {
        pub(crate) fn with(mut self, kind: u16, data: Vec<u8>) -> Made {
            self.info.push((kind, data));
            self
        }

        fn records(&self) -> Vec<Record> {
            let fonts = self.fonts.len() as i32;
            let mut counts = vec![0, fonts, fonts, fonts, fonts, fonts, fonts, fonts];
            counts.resize(18, 0);
            let mut inner = Vec::new();
            for font in self.fonts.repeat(7) {
                inner.push(record(3, [&[0][..], &text(font)].concat(), Vec::new()));
            }
            inner.extend(self.info.iter().map(|(kind, data)| record(*kind, data.clone(), Vec::new())));
            vec![record(0, vec![0; 26], Vec::new()), record(1, longs(&counts), inner)]
        }

        pub(crate) fn file(&self) -> Vec<u8> {
            let put = |data: Vec<u8>| if self.is_packed { pack(&data) } else { data };
            let mut head = b"HWP Document File".to_vec();
            head.resize(32, 0);
            head.extend(longs(&[self.version, self.flags | i32::from(self.is_packed)]));
            head.resize(256, 0);
            let mut ole = Writer::new([0; 16]);
            ole.add("FileHeader", head);
            ole.add("DocInfo", put(stream(&self.records())));
            for (at, section) in self.sections.iter().enumerate() {
                ole.add(&format!("BodyText/Section{at}"), put(stream(section)));
            }
            for (name, data) in &self.streams {
                ole.add(name, data.clone());
            }
            ole.finish().unwrap()
        }
    }
}
