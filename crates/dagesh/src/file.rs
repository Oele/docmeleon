//! The tags of a file and what stands between them.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

use crate::pack;

const START: &[u8] = b"<VER ";
const MAKERS: [&[u8]; 2] = [b"Dagesh for ", b"Accent for "];
/// The tag that says how the rest is kept.
const KEPT: &[u8] = b"FILEFORMAT";
/// What it can say: that the rest is packed, that this is a sheet with styles and no document, and that the document uses the styles
/// of such a sheet.
const PACKED: u32 = 2;
const SHEET: u32 = 4;
const LINKED: u32 = 8;
/// No tag is as long as this.
const LONGEST: usize = 8192;
/// What stands before a picture: where it is and how large, and for one kind what Windows wants to know of it.
const BEFORE_METAFILE: usize = 16;
const BEFORE_BITMAP: usize = 18;

/// A document of Dagesh or Accent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// A piece of the text of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// Letters, in the character set of their language, with a few codes that begin with `\`. An end of a line means nothing.
    Text(&'a [u8]),
    /// A tag.
    Tag(Tag<'a>),
    /// The tag of a picture, what stands before the picture, and the picture itself, which ends where the file ends.
    Picture(Tag<'a>, &'a [u8], &'a [u8]),
    /// The start of a tag that has no end.
    Broken,
}

/// A tag without what is around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag<'a>(Cow<'a, [u8]>);

/// Whether the bytes are those of a document of Dagesh or Accent.
pub fn is_dagesh(data: &[u8]) -> bool {
    let Some(rest) = data.strip_prefix(START) else { return false };
    let maker = rest.iter().take(200).position(|&byte| byte == b'>').map_or(&[][..], |end| &rest[..end]);
    MAKERS.iter().any(|name| maker.windows(name.len()).any(|part| part == *name))
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_dagesh(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// The text with its tags, unpacked if it was packed, and whether all of it is there. How far a part is from the start holds for
    /// this text.
    pub fn text(&self, budget: &mut Budget) -> Result<(Cow<'_, [u8]>, bool), Error> {
        let whole = (Cow::Borrowed(&*self.data), true);
        let mut place = 0;
        for (at, part) in parts(&self.data) {
            budget.work(at - place)?;
            place = at;
            let Part::Tag(tag) = part else { continue };
            if tag.name() != KEPT {
                if tag.name() == b"SECT" || tag.name() == b"P" {
                    break;
                }
                continue;
            }
            let flags = tag.words().next().and_then(|word| word.parse().ok()).unwrap_or(0u32);
            if flags & SHEET != 0 {
                return Err(Error::NoText);
            }
            if flags & !(PACKED | LINKED) != 0 {
                return Err(Error::UnsupportedVersion);
            }
            if flags & PACKED == 0 {
                return Ok(whole);
            }
            let end = at + 1 + self.data[at..].iter().position(|&byte| byte == b'>').unwrap_or(0);
            let packed = &self.data[end..];
            let (text, is_whole) = pack::unpack(packed.strip_prefix(b"\r\n").unwrap_or(packed), budget)?;
            budget.memory(end + text.len())?;
            return Ok(([&self.data[..end], &text[..]].concat().into(), is_whole));
        }
        Ok(whole)
    }
}

impl Tag<'_> {
    /// Its first word.
    pub fn name(&self) -> &[u8] {
        self.split().0
    }

    /// What stands behind that.
    pub fn rest(&self) -> &[u8] {
        self.split().1
    }

    fn split(&self) -> (&[u8], &[u8]) {
        let end = self.0.iter().position(|&byte| byte == b' ');
        end.map_or((&self.0, &[]), |end| (&self.0[..end], &self.0[end + 1..]))
    }

    /// The words behind the first. One that is no plain text is empty.
    pub fn words(&self) -> impl Iterator<Item = &str> {
        let words = self.rest().split(|&byte| byte == b' ').filter(|word| !word.is_empty());
        words.map(|word| str::from_utf8(word).unwrap_or_default())
    }

    /// How long the picture is that stands behind this tag, and what is before it.
    fn picture(&self) -> Option<(usize, usize)> {
        let (name, mut words) = (self.name(), self.words());
        if name != b"GRAPHIC" && !(name == b"FLD" && words.next() == Some("GRAPHIC")) {
            return None;
        }
        let head = match words.next()? {
            "WMF" => BEFORE_METAFILE,
            "BMP" => BEFORE_BITMAP,
            _ => return None,
        };
        Some((head, words.next()?.parse().ok()?))
    }
}

/// The parts of a text with tags, each with where it begins.
pub fn parts(data: &[u8]) -> impl Iterator<Item = (usize, Part<'_>)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let place = at;
        let rest = data.get(at..).filter(|rest| !rest.is_empty())?;
        if rest[0] != b'<' {
            let mut end = 0;
            while end < rest.len() && rest[end] != b'<' {
                end += if rest[end] == b'\\' { 2 } else { 1 };
            }
            let end = end.min(rest.len());
            at += end;
            return Some((place, Part::Text(&rest[..end])));
        }
        let Some(len) = end_of_tag(rest) else {
            at += 1;
            return Some((place, Part::Broken));
        };
        let inside = &rest[1..len];
        let tag = Tag(if inside.contains(&b'\r') || inside.contains(&b'\n') {
            inside.iter().copied().filter(|byte| !matches!(byte, b'\r' | b'\n')).collect::<Vec<_>>().into()
        } else {
            inside.into()
        });
        at += len + 1;
        let Some((head, len)) = tag.picture() else { return Some((place, Part::Tag(tag))) };
        let rest = &data[at..];
        let rest = rest.strip_prefix(b"\r\n").unwrap_or(rest);
        let (head, rest) = rest.split_at(head.min(rest.len()));
        let picture = &rest[..len.min(rest.len())];
        at = data.len() - rest.len() + picture.len();
        Some((place, Part::Picture(tag, head, picture)))
    })
}

/// Where the `>` of a tag is. In quotes one means nothing.
fn end_of_tag(rest: &[u8]) -> Option<usize> {
    let mut is_quoted = false;
    let mut first = None;
    for (at, &byte) in rest.iter().enumerate().take(LONGEST).skip(1) {
        match byte {
            b'"' => is_quoted = !is_quoted,
            b'>' if !is_quoted => return Some(at),
            b'>' => first = first.or(Some(at)),
            b'<' if !is_quoted => break,
            _ => {}
        }
    }
    // Quotes that do not come in pairs are none.
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_text() {
        let data = b"one\\<two<FT 1 22\r\n Arial><X \"a>b\"><<P>\\";
        let found: Vec<_> = parts(data).collect();
        let tag = |text: &'static [u8]| Part::Tag(Tag(text.into()));
        let expected = [
            (0, Part::Text(b"one\\<two")),
            (8, tag(b"FT 1 22 Arial")),
            (25, tag(b"X \"a>b\"")),
            (34, Part::Broken),
            (35, tag(b"P")),
            (38, Part::Text(b"\\")),
        ];
        assert_eq!(found, expected);
        let Part::Tag(font) = &found[1].1 else { panic!() };
        assert_eq!((font.name(), font.rest()), (&b"FT"[..], &b"1 22 Arial"[..]));
        assert_eq!(font.words().collect::<Vec<_>>(), ["1", "22", "Arial"]);
    }

    #[test]
    fn pictures() {
        let data = [b"<FLD GRAPHIC WMF 3 ALT \"x\">\r\n", &[b'<'; 19][..], b"</P>"].concat();
        let found: Vec<_> = parts(&data).map(|(_, part)| part).collect();
        assert!(matches!(found[..], [Part::Picture(_, head, b"<<<"), Part::Tag(_)] if head.len() == 16));
        // One that is cut off, and one that is too long.
        for data in [&b"<GRAPHIC BMP 9>"[..], b"<GRAPHIC BMP 99999999999>12345678901234567890"] {
            assert!(
                matches!(parts(data).last(), Some((0, Part::Picture(_, _, picture))) if picture.len() < 9)
            );
        }
    }

    #[test]
    fn quotes_without_another() {
        let found: Vec<_> = parts(b"<A \"b><P>text").map(|(_, part)| part).collect();
        assert_eq!(found.len(), 3, "{found:?}");
    }
}
