//! Documents of geoWrite on the Commodore 64.

use super::bytes;

/// How many bytes of a file a sector of its disk has.
const SECTOR: usize = 254;

/// A document in parts.
pub(crate) struct Disc {
    pub(crate) class: Vec<u8>,
    pub(crate) name: Vec<u8>,
    pub(crate) notes: Vec<u8>,
    /// The number of the first page, two bits, and the height of the header, the footer and the page.
    pub(crate) facts: [u16; 5],
    /// Their numbers, and what is in them.
    pub(crate) records: Vec<(usize, Vec<u8>)>,
}

impl Disc {
    /// One of version 2.1 with these pages.
    pub(crate) fn new(pages: &[&[u8]]) -> Disc {
        Disc {
            class: b"Write Image V2.1".to_vec(),
            name: b"A letter".to_vec(),
            notes: b"To nobody".to_vec(),
            facts: [1, 0, 0, 0, 752],
            records: pages.iter().map(|page| page.to_vec()).enumerate().collect(),
        }
    }

    pub(crate) fn file(&self) -> Vec<u8> {
        let mut name = self.name.clone();
        name.resize(16, 0xa0);
        let [first, title, header, footer, height] = self.facts;
        let mut all = bytes(
            3 * SECTOR,
            &[
                (0, &[0x83]),
                (3, &name),
                (21, &[1, 7]),
                (30, b"PRG formatted GEOS file V1.0"),
                (329, &self.class),
                (389, &first.to_le_bytes()),
                (391, &[title as u8]),
                (392, &header.to_le_bytes()),
                (394, &footer.to_le_bytes()),
                (396, &height.to_le_bytes()),
                (412, &self.notes),
            ],
        );
        for (number, record) in &self.records {
            let sectors = record.len().div_ceil(SECTOR).max(1);
            let last = record.len() - (sectors - 1) * SECTOR;
            all[2 * SECTOR + 2 * number..][..2].copy_from_slice(&[sectors as u8, last as u8 + 1]);
        }
        let mut records: Vec<_> = self.records.iter().collect();
        records.sort_by_key(|(number, _)| *number);
        for (_, record) in records {
            all.extend(record);
            all.resize(all.len().next_multiple_of(SECTOR), 0);
        }
        all
    }
}

/// A ruler: the left and the right edge, the first line, bits, and tab stops.
pub(crate) fn ruler(left: u16, right: u16, first: u16, how: u8, tabs: &[u16]) -> Vec<u8> {
    let mut all = vec![17];
    let stops = (0..8).map(|n| tabs.get(n).copied().unwrap_or(right));
    [left, right].into_iter().chain(stops).chain([first]).for_each(|place| all.extend(place.to_le_bytes()));
    all.extend([how, 0, 0, 0]);
    all
}

/// From here on letters are of this font and size, and look like this.
pub(crate) fn look(font: u16, size: u16, bits: u8) -> Vec<u8> {
    let [low, high] = (font << 6 | size).to_le_bytes();
    vec![23, low, high, bits]
}
