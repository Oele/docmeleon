//! Objects of other programs as the first version of OLE stores them: Windows Write, and what files of others kept of that time.
//! Described in Microsoft's [MS-OLEDS], section 2.2.

/// The kinds that an object can be.
const LINK: u32 = 1;
const EMBEDDED: u32 = 2;
const STATIC: u32 = 3;
const SHOWN: u32 = 5;
const VERSION: u32 = 0x501;

/// An object.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Object<'a> {
    /// The name of its kind: of the program that it is of, or of the picture if there is only that.
    pub class: &'a [u8],
    /// What the program made of it.
    pub native: Option<&'a [u8]>,
    /// What it looks like, if that is stored.
    pub shown: Option<Shown<'a>>,
}

/// What an object looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown<'a> {
    /// The name of the kind of picture: "METAFILEPICT", "BITMAP" or "DIB".
    pub kind: &'a [u8],
    /// How wide it is, in 1/2540 inch; negative or 0 if that is not known.
    pub width: i32,
    /// How high it is, which most files have as a negative number.
    pub height: i32,
    /// The picture. A metafile has 8 bytes before it.
    pub data: &'a [u8],
}

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(taken)
    }

    fn long(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Text with its length before it, and a 0 at its end.
    fn text(&mut self) -> Option<&'a [u8]> {
        let len = self.long()?;
        let text = self.take(usize::try_from(len).ok()?)?;
        Some(text.split(|&b| b == 0).next().unwrap_or_default())
    }

    /// As many bytes as are said to follow, or as there are.
    fn rest(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.long()?).ok()?;
        self.take(len.min(self.0.len()))
    }

    fn shown(&mut self, kind: &'a [u8]) -> Option<Shown<'a>> {
        let (width, height) = (self.long()? as i32, self.long()? as i32);
        Some(Shown { kind, width, height, data: self.rest()? })
    }
}

/// The object in these bytes, as far as they go; none if they are no object.
pub fn object(data: &[u8]) -> Option<Object<'_>> {
    let mut data = Bytes(data);
    data.long()?;
    let kind = data.long()?;
    let mut object = Object { class: data.text()?, ..Object::default() };
    match kind {
        STATIC | SHOWN => object.shown = data.shown(object.class),
        LINK | EMBEDDED => {
            // What it is called and which part of it is meant.
            data.text()?;
            data.text()?;
            if kind == EMBEDDED {
                object.native = data.rest();
            } else {
                data.text()?;
                data.take(8)?;
            }
            let _version = data.long();
            if data.long() == Some(SHOWN)
                && let Some(kind) = data.text()
            {
                object.shown = data.shown(kind);
            }
        }
        _ => return None,
    }
    Some(object)
}

/// The bytes of an object that is only a picture.
pub fn picture(shown: &Shown<'_>) -> Vec<u8> {
    let mut out = Vec::with_capacity(shown.data.len() + 40);
    let name = shown.kind.len() as u32 + 1;
    [VERSION, STATIC, name].iter().for_each(|n| out.extend(n.to_le_bytes()));
    out.extend_from_slice(shown.kind);
    out.push(0);
    [shown.width, shown.height].iter().for_each(|n| out.extend(n.to_le_bytes()));
    out.extend((shown.data.len() as u32).to_le_bytes());
    out.extend_from_slice(shown.data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIB: Shown<'_> = Shown { kind: b"DIB", width: 254, height: -508, data: b"abc" };

    #[test]
    fn a_picture_comes_back() {
        let data = picture(&DIB);
        assert_eq!(object(&data), Some(Object { class: b"DIB", native: None, shown: Some(DIB) }));
        // One that ends too soon has what is there.
        let short = object(&data[..data.len() - 1]).unwrap().shown.unwrap();
        assert_eq!(short.data, b"ab");
        assert_eq!(object(&data[..20]).unwrap().shown, None);
        assert_eq!([object(b""), object(&[9; 40])], [None; 2]);
    }

    #[test]
    fn an_object_with_and_without_a_picture() {
        let long = |n: u32| n.to_le_bytes().to_vec();
        let text = |text: &str| [long(text.len() as u32 + 1), text.as_bytes().to_vec(), vec![0]].concat();
        let picture = {
            let mut picture = picture(&DIB);
            picture[4] = SHOWN as u8;
            picture
        };
        let start = [long(VERSION), long(EMBEDDED), text("PBrush"), long(0), text("0 0 9 9")].concat();
        let data = [start.clone(), long(2), b"BM".to_vec(), picture.clone()].concat();
        let found = Object { class: b"PBrush", native: Some(b"BM"), shown: Some(DIB) };
        assert_eq!(object(&data), Some(found));
        let data = [start, long(2), b"BM".to_vec(), long(VERSION), long(0)].concat();
        assert_eq!(object(&data), Some(Object { shown: None, ..found }));
        let link =
            [long(VERSION), long(LINK), text("PBrush"), text("C:\\A.BMP"), text("0"), long(0)].concat();
        let data = [link, vec![0; 8], picture].concat();
        assert_eq!(object(&data), Some(Object { native: None, ..found }));
    }
}
