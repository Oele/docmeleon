//! The fields that a file is made of.

use docmeleon_core::Error;

/// What a field is: its class and its type.
pub(crate) type Kind = [u8; 2];

pub(crate) const FORMAT_PREFIX: Kind = [0xe1, 0x03];
pub(crate) const UNIT_PREFIX: Kind = [0xe1, 0x04];
pub(crate) const PRIMARY_FORMAT: Kind = [0xe2, 0x01];
pub(crate) const ALTERNATE_FORMAT: Kind = [0xe2, 0x02];
pub(crate) const UNIT_FORMAT: Kind = [0xe2, 0x04];
pub(crate) const DOCUMENT: Kind = [0xe2, 0x05];
pub(crate) const TO_PRIMARY: Kind = [0xe3, 0x01];
pub(crate) const TO_ALTERNATE: Kind = [0xe3, 0x02];
pub(crate) const BACK_TO_FORMAT: Kind = [0xe3, 0x03];
pub(crate) const HEADER_PLACE: Kind = [0xe5, 0x01];
pub(crate) const FOOTER_PLACE: Kind = [0xe5, 0x04];
pub(crate) const PAGE: Kind = [0xe5, 0x07];
pub(crate) const PAGE_NUMBERS: Kind = [0xe5, 0x08];
pub(crate) const LINES: Kind = [0xe6, 0x01];
pub(crate) const TABS: Kind = [0xe6, 0x02];
/// Headers and footers for all pages, odd ones and even ones are the types 1 to 6 of this class, the text is type 7.
pub(crate) const TEXT_CLASS: u8 = 0xe8;
pub(crate) const BODY: Kind = [TEXT_CLASS, 0x07];

/// The length, the kind and one more byte.
const HEAD: usize = 5;

/// A part of a file that says itself what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field<'a> {
    /// Where in the data its content begins.
    pub place: usize,
    /// Its class and its type, as in IBM's description.
    pub kind: [u8; 2],
    /// Its content, which can be fields again.
    pub bytes: &'a [u8],
}

/// The fields one after another, and what is left when no more can be read.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fields<'a> {
    data: &'a [u8],
    at: usize,
    start: usize,
    /// A field said that it is longer than what there is.
    is_cut: bool,
}

impl<'a> Fields<'a> {
    /// The fields in this data, which itself begins at a place.
    pub(crate) fn new(data: &'a [u8], start: usize) -> Fields<'a> {
        Fields { data, at: 0, start, is_cut: false }
    }

    /// Whether something is left that is no field and is not there to fill the last block.
    fn is_damaged(&self) -> bool {
        self.is_cut || self.data[self.at..].iter().any(|byte| !matches!(byte, 0 | 0x1a))
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Field<'a>;

    fn next(&mut self) -> Option<Field<'a>> {
        let rest = &self.data[self.at..];
        let (&[high, low, class, kind, _], _) = rest.split_first_chunk::<HEAD>()?;
        let length = usize::from(u16::from_be_bytes([high, low]));
        if length < HEAD {
            return None;
        }
        self.is_cut |= length > rest.len();
        let bytes = &rest[HEAD..length.min(rest.len())];
        let place = self.start + self.at + HEAD;
        self.at += length.min(rest.len());
        Some(Field { place, kind: [class, kind], bytes })
    }
}

/// Whether data is a document in this format: it begins with the unit that says what holds for all of it.
pub fn is_dca(data: &[u8]) -> bool {
    let mut fields = Fields::new(data, 0);
    let is = |field: Option<Field<'_>>, kind: Kind| field.is_some_and(|field| field.kind == kind);
    is(fields.next(), FORMAT_PREFIX) && fields.at == HEAD && is(fields.next(), DOCUMENT)
}

/// A file.
#[derive(Clone, Copy, Debug)]
pub struct File<'a> {
    data: &'a [u8],
    is_damaged: bool,
}

impl<'a> File<'a> {
    /// Reads the fields of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if !is_dca(data) {
            return Err(Error::NotThisFormat);
        }
        let mut fields = Fields::new(data, 0);
        fields.by_ref().for_each(drop);
        Ok(File { data, is_damaged: fields.is_damaged() })
    }

    /// The bytes of the file: the same as it was read from.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Its fields, one after another.
    pub fn fields(&self) -> impl Iterator<Item = Field<'a>> + use<'a> {
        Fields::new(self.data, 0)
    }

    /// Whether it ends in the middle of a field, or with something that is none.
    pub fn is_damaged(&self) -> bool {
        self.is_damaged
    }

    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }
}
