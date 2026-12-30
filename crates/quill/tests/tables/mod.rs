//! Files of Quill's, made of a text and three tables.

/// How a paragraph stands: the columns of its left edge, its first line and its right edge, its justification and its tab stops.
pub(crate) type Shape = [u8; 5];

pub(crate) const SHAPE: Shape = [9, 14, 69, 2, 1];

pub(crate) struct Made<'a> {
    pub(crate) is_ql: bool,
    /// The header and the footer.
    pub(crate) bands: [&'a [u8]; 2],
    pub(crate) text: Vec<&'a [u8]>,
    /// Of the header, the footer and the text; those that there are not are as [`SHAPE`].
    pub(crate) shapes: Vec<Shape>,
    /// The upper and the lower margin, empty lines between two, the length of the page and the first number.
    pub(crate) lines: [u8; 5],
    /// Of the header and the footer: where it is, how far from the text, and whether it is bold.
    pub(crate) places: [[u8; 3]; 2],
    /// Tab stops with their numbers.
    pub(crate) tabs: Vec<(u8, Vec<[u8; 2]>)>,
}

impl<'a> Made<'a> {
    /// A file with a text and no more.
    pub(crate) fn with(text: &[&'a [u8]]) -> Made<'a> {
        Made {
            is_ql: true,
            bands: [b""; 2],
            text: text.to_vec(),
            shapes: vec![],
            lines: [6, 3, 0, 66, 1],
            places: [[0, 2, 0], [0, 2, 1]],
            tabs: vec![(1, vec![[19, 0], [29, 0]])],
        }
    }

    fn word(&self, n: usize) -> [u8; 2] {
        if self.is_ql { (n as u16).to_be_bytes() } else { (n as u16).to_le_bytes() }
    }

    fn long(&self, n: usize) -> [u8; 4] {
        if self.is_ql { (n as u32).to_be_bytes() } else { (n as u32).to_le_bytes() }
    }

    fn words(&self, words: &[usize]) -> Vec<u8> {
        words.iter().flat_map(|&word| self.word(word)).collect()
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let all: Vec<&[u8]> = self.bands.iter().chain(&self.text).copied().collect();
        let mut text = Vec::new();
        // The first entry of the table is of no paragraph.
        let mut entries = vec![0xee; 14];
        for (at, line) in all.iter().enumerate() {
            entries.extend(self.long(20 + text.len()));
            entries.extend(self.word(line.len() + 1));
            entries.push(0);
            entries.extend(self.shapes.get(at).unwrap_or(&SHAPE));
            entries.extend([0, 1]);
            text.extend_from_slice(line);
            text.push(0);
        }
        let paragraphs = [self.words(&[14, 8, all.len(), all.len()]), entries].concat();
        let free = [self.words(&[6, 4, 0, 4]), vec![0; 30]].concat();
        let layout = self.layout();
        let mut out = [&self.word(20)[..], b"vrm1qdf0", &self.long(20 + text.len())].concat();
        out.extend(self.words(&[paragraphs.len(), free.len(), layout.len()]));
        out.extend([text, paragraphs, free, layout].concat());
        out
    }

    fn layout(&self) -> Vec<u8> {
        let mut tabs = Vec::new();
        for (number, stops) in &self.tabs {
            tabs.extend([*number, 2 + 2 * stops.len() as u8]);
            tabs.extend(stops.concat());
        }
        // Two more bytes are in use, mostly zeros, and behind them is what was left there.
        tabs.extend([108, 2]);
        let used = tabs.len();
        tabs.extend([1, 6, 40, 1, 50, 1]);
        let [top, bottom, gap, length, first] = self.lines;
        let [header, footer] = self.places;
        let mut out = if self.is_ql {
            vec![bottom, 0, gap, length, first, 0, top, 0]
        } else {
            vec![bottom, gap, length, first, top, 0, 0, 0, 0, 1]
        };
        out.extend(self.words(&[0, tabs.len(), used]));
        out.extend([header[0], footer[0], header[1], footer[1], header[2], footer[2]]);
        out.extend(tabs);
        out
    }
}
