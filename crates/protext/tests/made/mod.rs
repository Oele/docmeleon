//! Files as the program makes them, with a head such as version 6 has.
#![allow(dead_code, reason = "not every test needs all of it")]

/// A4 with an inch at each side, and a third of one between the text and a header or a footer.
pub(crate) const PAPER: [u16; 18] =
    [1, 42128, 29764, 3600, 3600, 3600, 3600, 0, 0, 0x24, 0, 0, 0, 1200, 1200, 0, 0, 0];
/// The settings: the ruler of headers and footers, commands, and the ruler of the text.
pub(crate) const SETTINGS: &[u8] = b">------------------------------C------------------------------R\r\n>BL on\r\n>WO on\r\n>RJ off\r\n>HY 100\r\n>TL  \r\n>LS 1\r\n>SQ on\r\n>----!----!----!----!-----------------------------------------R\r\n";

/// A file of version 6.
pub(crate) struct Made<'a> {
    pub(crate) machine: u16,
    pub(crate) paper: [u16; 18],
    pub(crate) styles: &'a [u8],
    pub(crate) settings: &'a [u8],
    pub(crate) text: &'a [u8],
}

impl Default for Made<'_> {
    fn default() -> Self {
        Made { machine: 1, paper: PAPER, styles: b"", settings: SETTINGS, text: b"" }
    }
}

impl Made<'_> {
    pub(crate) fn file(&self) -> Vec<u8> {
        let words = |words: &[u16]| words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>();
        let mut parts = Vec::new();
        let mut part = |kind: u16, data: &[u8]| {
            parts.extend(words(&[data.len() as u16 + 8, kind, 0, 8]));
            parts.extend(data);
        };
        part(1, &[7, 0, 0, 0]);
        part(6, &[0; 4]);
        part(0xb, &words(&self.paper));
        if !self.styles.is_empty() {
            part(0xf, &[self.styles, b"\0"].concat());
        }
        part(0x10, &[self.settings, b"\0"].concat());
        let start = 28 + parts.len() as u32;
        let mut file = b"\0\0PROT".to_vec();
        file.extend(words(&[1, 2, self.machine, 1, 200, 0, 28]));
        file.extend(start.to_le_bytes());
        file.extend((start + self.text.len() as u32).to_le_bytes());
        file.extend(parts);
        file.extend(self.text);
        file
    }
}

/// A file as the disc system of the Amstrad CPC keeps it.
pub(crate) fn on_cpc(text: &[u8]) -> Vec<u8> {
    let mut head = vec![0; 128];
    head[1..12].copy_from_slice(b"LETTER  TXT");
    head[64..66].copy_from_slice(&(text.len() as u16).to_le_bytes());
    let sum = head[..67].iter().fold(0_u16, |sum, &byte| sum + u16::from(byte));
    head[67..69].copy_from_slice(&sum.to_le_bytes());
    head.extend(text);
    head
}
