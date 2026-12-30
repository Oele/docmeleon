//! Files of Atari Works, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

/// Where the counts are, and where the lists begin.
pub(crate) const COUNTS: usize = 0x13e;
pub(crate) const LISTS: usize = 0x172;
/// The font that most texts here have.
pub(crate) const PLAIN: [u16; 3] = [0x288, 12, 0];

/// A paragraph with its lines.
#[derive(Clone, Debug)]
pub(crate) struct Paragraph {
    /// The left edge of the first line and of the others, and the right edge.
    pub edges: [i16; 3],
    /// The room between lines and the alignment.
    pub format: u8,
    pub leading: i16,
    pub look: [u16; 3],
    pub stops: Vec<u16>,
    pub fields: Vec<(u32, &'static str)>,
    pub text: Vec<u8>,
    /// For each line its bits and its height.
    pub lines: Vec<[u16; 2]>,
}

impl Default for Paragraph {
    fn default() -> Paragraph {
        Paragraph {
            edges: [0, 0, 594],
            format: 0x11,
            leading: 0,
            look: PLAIN,
            stops: Vec::new(),
            fields: Vec::new(),
            text: Vec::new(),
            lines: vec![[0, 19]],
        }
    }
}

pub(crate) fn text(text: &[u8]) -> Paragraph {
    Paragraph { text: text.into(), ..Paragraph::default() }
}

/// The code for another look.
pub(crate) fn look(look: [u16; 3]) -> Vec<u8> {
    let mut data = vec![0];
    data.extend(look.iter().flat_map(|number| number.to_be_bytes()));
    data.push(0);
    data
}

/// Something beside the text: its kind, its left and top edge, how wide and high it is, and for a picture its bytes.
pub(crate) fn object(kind: u8, edges: [i32; 4], data: Option<&[u8]>) -> Vec<u8> {
    let mut entry = vec![0; 176];
    entry[2] = kind;
    entry[3] = 1;
    entry[4..6].copy_from_slice(&(edges[0] as i16).to_be_bytes());
    entry[6..10].copy_from_slice(&edges[1].to_be_bytes());
    entry[10..12].copy_from_slice(&(edges[2] as i16).to_be_bytes());
    entry[12..14].copy_from_slice(&(edges[3] as i16).to_be_bytes());
    if let Some(data) = data {
        entry.extend((data.len() as u32).to_be_bytes());
        entry.extend(data);
    }
    entry
}

/// A note.
pub(crate) fn note(text: &[u8]) -> Vec<u8> {
    let mut entry = vec![0; 144];
    entry[1] = 2;
    entry[2..6].copy_from_slice(&(text.len() as u32).to_be_bytes());
    entry.extend(text);
    entry
}

/// A header or a footer in a font.
pub(crate) fn band(text: &[u8], font: &[u8], look: [u16; 3], quarters: f32) -> Vec<u8> {
    let mut data = text.to_vec();
    data.resize(72, 0);
    data.extend(font);
    data.resize(72 + 32, 0);
    data.extend(look.iter().flat_map(|number| number.to_be_bytes()));
    data.extend(real(quarters));
    data
}

/// A number of eight bytes is one of four with more behind the point.
pub(crate) fn real(number: f32) -> [u8; 8] {
    let [a, b, c, d] = number.to_be_bytes();
    [a, b, c, d, 0, 0, 0, 0]
}

/// What a file is made of.
#[derive(Clone, Debug)]
pub(crate) struct Made {
    pub page: [f32; 6],
    pub bands: [Vec<u8>; 2],
    pub first_page: u16,
    pub paragraphs: Vec<Paragraph>,
    pub objects: Vec<Vec<u8>>,
    pub notes: Vec<Vec<u8>>,
    pub fonts: Vec<(u32, &'static str)>,
}

impl Default for Made {
    fn default() -> Made {
        let band = band(b"", b"Dutch", [14, 12, 0], 2.0);
        Made {
            page: [34.0, 44.0, 4.0, 4.0, 5.0, 3.0],
            bands: [band.clone(), band],
            first_page: 1,
            paragraphs: Vec::new(),
            objects: Vec::new(),
            notes: Vec::new(),
            fonts: vec![(0x288, "Bitstream Charter"), (4, "Swiss 721 Bold Italic"), (9, "ZapfDingbats")],
        }
    }
}

pub(crate) fn file(paragraphs: &[Paragraph]) -> Vec<u8> {
    Made { paragraphs: paragraphs.into(), ..Made::default() }.bytes()
}

impl Made {
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut data = b"10\0\x01\0\x10".to_vec();
        data.resize(0x20, 0);
        data.extend([0, 1]);
        self.page.iter().for_each(|&number| data.extend(real(number)));
        self.bands.iter().for_each(|band| data.extend(band));
        assert_eq!(data.len(), COUNTS);
        let lines = self.paragraphs.iter().map(|paragraph| paragraph.lines.len()).sum::<usize>() as u16;
        let fields = self.paragraphs.iter().map(|paragraph| paragraph.fields.len()).sum::<usize>() as u16;
        let [paragraphs, objects] = [self.paragraphs.len(), self.objects.len()].map(|len| len as u16);
        let [fonts, notes] = [self.fonts.len(), self.notes.len()].map(|len| len as u16);
        let counts = [26, 2, self.first_page, 1, paragraphs, lines, objects, fields, fonts, notes];
        data.extend(counts.iter().flat_map(|count| count.to_be_bytes()));
        data.resize(LISTS, 0);
        for [bits, height] in self.paragraphs.iter().flat_map(|paragraph| &paragraph.lines) {
            data.extend([*bits, 0, 0, 100, *height, 4, 0, 0].iter().flat_map(|number| number.to_be_bytes()));
        }
        let mut line = 0;
        for paragraph in &self.paragraphs {
            line += paragraph.lines.len() as u16;
            data.extend(paragraph.edges.iter().flat_map(|number| number.to_be_bytes()));
            data.extend((paragraph.stops.len() as u16).to_be_bytes());
            data.extend([paragraph.format, 0]);
            data.extend(paragraph.look.iter().flat_map(|number| number.to_be_bytes()));
            data.extend(paragraph.leading.to_be_bytes());
            let more = [0, paragraph.text.len() as u16, paragraph.fields.len() as u16, 0, 0, 0, line];
            data.extend(more.iter().flat_map(|number| number.to_be_bytes()));
            data.extend(paragraph.stops.iter().flat_map(|number| number.to_be_bytes()));
            for (place, name) in &paragraph.fields {
                let from = data.len();
                data.extend(place.to_be_bytes());
                data.extend(100_u32.to_be_bytes());
                data.extend(b"PEOPLE.STD");
                data.resize(from + 22, 0);
                data.extend(name.bytes());
                data.resize(from + 54, 0);
            }
        }
        data.extend(self.objects.concat());
        data.extend(self.notes.concat());
        for paragraph in &self.paragraphs {
            data.extend(&paragraph.text);
            data.push(b'\n');
        }
        for (number, name) in &self.fonts {
            let from = data.len();
            data.extend(number.to_be_bytes());
            data.extend(name.bytes());
            data.resize(from + 36, 0);
        }
        data
    }
}
