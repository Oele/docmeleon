//! The blocks of a file.

use std::borrow::Cow;

use docmeleon_core::{Error, Length, Unit};

/// How each file begins.
const MARK: &[u8] = b"PAP1";
/// From this version on a file says in which order its bytes are, and its letters are Unicode.
pub(crate) const UNICODE: u16 = 4000;
/// All lengths are in these: 320 of a point.
const UNIT: Unit = Unit::per_inch(320 * 72);

/// A file, of which only the start has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is a document of Papyrus.
pub fn is_papyrus(data: &[u8]) -> bool {
    Head::of(data).is_some()
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Papyrus.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_papyrus(data) { Ok(File { data: Cow::Borrowed(data) }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    /// The version of the program that wrote it: 8027 is 8.027.
    pub fn version(&self) -> u16 {
        Head::of(&self.data).map_or(0, |head| head.version)
    }

    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    pub(crate) fn blocks(&self) -> Result<Blocks<'_>, Error> {
        let head = Head::of(&self.data).ok_or(Error::NotThisFormat)?;
        Ok(Blocks { version: head.version, order: head.order, data: &self.data, start: head.len })
    }
}

/// In which order the bytes of numbers are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Order {
    /// The highest first, as on the Atari and the Mac.
    #[default]
    Big,
    /// The lowest first, as on a PC.
    Little,
}

impl Order {
    /// Two bytes as a number; 0 if they are not there.
    pub(crate) fn word(self, data: &[u8], at: usize) -> u16 {
        data.get(at..).and_then(<[u8]>::first_chunk).map_or(0, |bytes| match self {
            Order::Big => u16::from_be_bytes(*bytes),
            Order::Little => u16::from_le_bytes(*bytes),
        })
    }

    /// Four bytes as a number; 0 if they are not there.
    pub(crate) fn long(self, data: &[u8], at: usize) -> u32 {
        data.get(at..).and_then(<[u8]>::first_chunk).map_or(0, |bytes| match self {
            Order::Big => u32::from_be_bytes(*bytes),
            Order::Little => u32::from_le_bytes(*bytes),
        })
    }
}

/// What a file says of itself at its start.
struct Head {
    version: u16,
    order: Order,
    len: usize,
}

impl Head {
    fn of(data: &[u8]) -> Option<Head> {
        let version = Order::Big.word(data.strip_prefix(MARK)?, 0);
        let (order, len) = match data.get(8..10)? {
            _ if version < UNICODE => (Order::Big, 8),
            b"LL" => (Order::Big, 10),
            b"BB" => (Order::Little, 10),
            _ => return None,
        };
        (version >= 1000).then_some(Head { version, order, len })
    }
}

/// The blocks of a file, each with a name and a length before it.
pub(crate) struct Blocks<'a> {
    pub(crate) version: u16,
    pub(crate) order: Order,
    data: &'a [u8],
    start: usize,
}

/// One of them: where in the file it is, and what is in it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Block<'a> {
    pub(crate) place: usize,
    pub(crate) data: &'a [u8],
}

impl<'a> Blocks<'a> {
    /// The first block with a name.
    pub(crate) fn get(&self, name: &[u8; 4]) -> Option<Block<'a>> {
        self.iter().find(|(own, _)| own == name).map(|(_, block)| block)
    }

    fn iter(&self) -> impl Iterator<Item = ([u8; 4], Block<'a>)> {
        let mut at = self.start;
        std::iter::from_fn(move || {
            let head: &[u8; 8] = self.data.get(at..)?.first_chunk()?;
            let len = self.order.long(head, 4) as usize;
            let place = at + 8;
            let end = place.saturating_add(len).min(self.data.len());
            at = end;
            Some(([head[0], head[1], head[2], head[3]], Block { place, data: &self.data[place..end] }))
        })
    }

    /// Where the file ends too early, if it does.
    pub(crate) fn damage(&self) -> Option<usize> {
        let mut at = self.start;
        while let Some(head) = self.data.get(at..).and_then(<[u8]>::first_chunk::<8>) {
            at = (at + 8).saturating_add(self.order.long(head, 4) as usize);
        }
        (at != self.data.len()).then_some(self.data.len())
    }
}

/// A number of any length at a place: seven bits in each byte, the highest first, and a bit that says that more follow. Moves the place
/// behind it.
pub(crate) fn number(data: &[u8], at: &mut usize) -> Option<u32> {
    let mut number: u32 = 0;
    loop {
        let byte = *data.get(*at)?;
        *at += 1;
        number = number << 7 | u32::from(byte & 0x7f);
        if byte < 0x80 {
            return Some(number);
        }
    }
}

/// A length from the number for it.
pub(crate) fn length(number: impl Into<i64>) -> Length {
    Length::new(number.into(), UNIT)
}

/// Bytes with their length in one byte before them. Moves the place behind them.
pub(crate) fn short<'a>(data: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    let start = *at + 1;
    let end = start + usize::from(*data.get(*at)?);
    let bytes = data.get(start..end)?;
    *at = end;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_any_length() {
        let mut at = 0;
        let data = [0x05, 0x83, 0x40, 0x81, 0x80, 0x00, 0x80];
        assert_eq!([number(&data, &mut at), number(&data, &mut at)], [Some(5), Some(448)]);
        assert_eq!((number(&data, &mut at), number(&data, &mut at)), (Some(0x4000), None));
    }
}
