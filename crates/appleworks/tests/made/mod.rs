//! Files made here record by record.

/// A record of a file.
#[derive(Clone, Debug)]
pub(crate) enum Part {
    /// A line that goes on in the next one.
    Open(Vec<u8>),
    /// The last line of a paragraph.
    Line(Vec<u8>),
    /// A line without text.
    Return,
    /// Tab stops, a letter for each place.
    Ruler(Vec<u8>),
    /// An option and its number.
    Option(u8, u8),
}

/// The last line of a paragraph.
pub(crate) fn line(text: &[u8]) -> Part {
    Part::Line(text.to_vec())
}

pub(crate) fn option(kind: u8) -> Part {
    Part::Option(kind, 0)
}

/// Tab stops at every fifth place.
pub(crate) fn tabs(kind: u8) -> Vec<u8> {
    (0..79).map(|place| if place % 5 == 0 && place > 0 { kind } else { b'=' }).collect()
}

/// A file of version 3 with these tab stops, or of an older one, and with a margin that lines on the screen do not have.
pub(crate) fn file_with(tabs: &[u8], is_new: bool, least_margin: u8, parts: &[Part]) -> Vec<u8> {
    let mut data = vec![0; 300];
    data[4] = b'O';
    data[5..5 + tabs.len()].copy_from_slice(tabs);
    data[91] = least_margin;
    if is_new {
        data[183] = 30;
        data.extend([0x20, 0x61]);
    }
    for part in parts {
        let (column, end, text) = match part {
            Part::Open(text) => (0, 0, text),
            Part::Line(text) => (0, 0x80, text),
            Part::Ruler(text) => (0xff, 0, text),
            Part::Return => {
                data.extend([0, 0xd0]);
                continue;
            }
            &Part::Option(kind, number) => {
                data.extend([number, kind]);
                continue;
            }
        };
        let len = text.len() as u8;
        data.extend([len + 2, 0, column, end | len]);
        data.extend(text);
    }
    data.extend([0xff, 0xff]);
    data
}
