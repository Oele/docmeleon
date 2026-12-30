//! Files of Tempus Word, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

/// The end of a line, of a paragraph, of a page and of a page that was asked for.
pub(crate) const LINE: &[u8] = b"\r";
pub(crate) const END: &[u8] = b"\x0e";
pub(crate) const PAGE: &[u8] = b"\x0c\r";
pub(crate) const NEW_PAGE: &[u8] = b"\x0c\x0e";

/// What a file is made of. Without layouts it has a common one, and a first page with it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Made {
    pub fonts: Vec<&'static [u8]>,
    pub styles: Vec<Vec<u8>>,
    pub tabs: Vec<u8>,
    pub layouts: Vec<u8>,
    pub headers: Vec<u8>,
    pub footers: Vec<u8>,
    pub text: Vec<u8>,
}

impl Made {
    pub(crate) fn file(&self) -> Vec<u8> {
        let mut file = vec![0; 0x4d4];
        let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, b"\tT_WORD\t");
        put(0x1e, b"A. Writer");
        put(0x34, b"A titl\x81");
        put(0x344, b"some");
        put(0x36c, b"words");
        put(0x3a2, &[7, 3, 92]);
        put(0x475, b"2.00");
        for (n, font) in self.fonts.iter().enumerate() {
            put(0x70 + n * 14, font);
        }
        if !self.styles.is_empty() {
            put(0x48b, &[0xff]);
        }
        let common = [END, &layout([0; 4], &[[50, 60, 450, 640]], [0; 4])].concat();
        let layouts = if self.layouts.is_empty() { &common } else { &self.layouts };
        let areas = [&self.tabs, layouts, &self.headers, &self.footers];
        for (at, area) in [0x48c, 0x490, 0x496, 0x49a].into_iter().zip(areas) {
            put(at, &(area.len() as u32).to_be_bytes());
        }
        if !self.styles.is_empty() {
            let mut styles = self.styles.concat();
            styles.resize(32 * 108, 0);
            file.extend(styles);
        }
        for area in areas {
            file.extend(area);
        }
        file.extend([0; 8]);
        if self.layouts.is_empty() && self.text.get(4) != Some(&0x26) {
            file.extend(page(1, 0, 1, 0, 0));
        }
        file.extend(&self.text);
        file
    }
}

/// A file with a font and this text.
pub(crate) fn plain(text: &[&[u8]]) -> Vec<u8> {
    Made { fonts: vec![b"TIMES10.TWF"], text: text.concat(), ..Made::default() }.file()
}

/// A long code.
pub(crate) fn long(kind: u8, data: &[u8]) -> Vec<u8> {
    [&[0x1b, 0x1b][..], &(data.len() as u16 + 3).to_be_bytes(), &[kind], data, &[0x1b, 1]].concat()
}

/// A long code with words in it.
pub(crate) fn words(kind: u8, data: &[u16]) -> Vec<u8> {
    long(kind, &data.iter().flat_map(|word| word.to_be_bytes()).collect::<Vec<_>>())
}

/// Short codes.
pub(crate) fn short(codes: &[u8]) -> Vec<u8> {
    codes.iter().flat_map(|&code| [0x1b, code]).collect()
}

/// Text between short codes, before and behind it.
pub(crate) fn within(before: &[u8], text: &[u8], behind: &[u8]) -> Vec<u8> {
    [&short(before), text, &short(behind)].concat()
}

/// What a page begins with: its number, its tab stops, its layout, its header and its footer.
pub(crate) fn page(number: u16, tabs: u16, layout: u16, header: u8, footer: u8) -> Vec<u8> {
    let bands = u16::from_be_bytes([header, footer]);
    [words(0x26, &[number, tabs, 0x8000 | layout, bands, number, 0]), LINE.to_vec()].concat()
}

/// The end of a page, with what stands before the text of the next one.
pub(crate) fn turn(end: &[u8]) -> Vec<u8> {
    [end, &[0; 8]].concat()
}

/// A set of tab stops: the kind of each, and its place in points.
pub(crate) fn stops(stops: &[(u8, u16)]) -> Vec<u8> {
    let one = |&(kind, place): &(u8, u16)| {
        let [a, b] = (place.wrapping_mul(5) / 4).to_be_bytes();
        let [c, d] = place.to_be_bytes();
        [kind, a, b, c, d]
    };
    let stops: Vec<u8> = stops.iter().flat_map(one).collect();
    [&long(0x25, &[&[2], &stops[..], &[0, 0x7f, 0, 0, 0]].concat()), &b"stops\x0e"[..]].concat()
}

/// A page of 500 to 700 points: the left, the top, the right and the lower edge of the header, of the columns and of the footer.
pub(crate) fn layout(header: [u16; 4], columns: &[[u16; 4]], footer: [u16; 4]) -> Vec<u8> {
    let rect = |[left, top, right, bottom]: [u16; 4]| {
        [left, top, right, top, right, bottom, left, bottom, left, top.wrapping_add(1)]
    };
    let mut half = [0; 115];
    half[..10].copy_from_slice(&rect(header));
    for (n, &column) in columns.iter().enumerate() {
        half[(n + 1) * 10..][..10].copy_from_slice(&rect(column));
    }
    half[100..110].copy_from_slice(&rect(footer));
    half[110] = columns.len() as u16;
    let mut layout = [half, half].concat();
    layout.extend([4, 500, 700]);
    layout.resize(256, 0);
    [&words(0x2f, &layout), END].concat()
}

/// A style: its name, its bytes that are on, and others by their places.
pub(crate) fn style(name: &[u8], on: &[usize], bytes: &[(usize, u8)]) -> Vec<u8> {
    let mut style = vec![0; 108];
    style[14..14 + name.len()].copy_from_slice(name);
    for &at in on {
        style[at] = 0xff;
    }
    for &(at, byte) in bytes {
        style[at] = byte;
    }
    style
}
