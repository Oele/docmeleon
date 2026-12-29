//! Numbers and lists in the bytes of a file, the first byte the highest.

pub(crate) fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at.checked_add(2)?).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

pub(crate) fn signed(data: &[u8], at: usize) -> Option<i16> {
    word(data, at).map(|n| n as i16)
}

pub(crate) fn long(data: &[u8], at: usize) -> Option<u32> {
    data.get(at..at.checked_add(4)?).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The bytes at a place that has their number before them, and where the next thing is.
pub(crate) fn sized(data: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let from = at.checked_add(4)?;
    let to = from.checked_add(long(data, at)? as usize)?;
    Some((data.get(from..to)?, to))
}

/// Items that are all as long, with what the file says of them.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Items<'a> {
    /// What is before the first.
    pub(crate) extra: &'a [u8],
    size: usize,
    items: &'a [u8],
}

impl<'a> Items<'a> {
    /// How long the numbers before them are.
    const HEAD: usize = 12;

    pub(crate) fn of(list: &'a [u8]) -> Option<Items<'a>> {
        let [count, size, extra] = [0, 6, 8].map(|at| word(list, at).map(usize::from));
        let from = Items::HEAD + extra?;
        // The last ones are left out if the list is too short.
        let items = list.get(from..)?;
        let size = size?;
        let to = (count? * size).min(items.len());
        Some(Items { extra: &list[Items::HEAD..from], size, items: &items[..to] })
    }

    pub(crate) fn size(&self) -> usize {
        self.size
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &'a [u8]> + use<'a> {
        self.items.chunks_exact(self.size.max(1))
    }
}
