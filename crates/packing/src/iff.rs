//! The chunks of IFF files, in which programs for the Amiga keep their documents, as "EA IFF 85" of Electronic Arts and Commodore has
//! them.
//!
//! A chunk is a name of four letters, a length of four bytes, the highest first, and so many bytes; one byte more follows if the
//! length is odd. A file is one chunk with the name `FORM`: its first four bytes say what it is a form of, and the rest is chunks again.

/// The name of a chunk, or of a form.
pub type Name = [u8; 4];

/// The names of chunks that have chunks in them: one of all kinds, and one of forms.
const FORM: Name = *b"FORM";
const LIST: Name = *b"CAT ";
/// How long the name and the length are.
const HEAD: usize = 8;

/// A form: what it is, and its chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form<'a> {
    /// What it is a form of.
    pub name: Name,
    /// Its chunks.
    pub chunks: Chunks<'a>,
}

impl<'a> Form<'a> {
    /// The form that a file is.
    pub fn of(file: &'a [u8]) -> Option<Form<'a>> {
        Form::whole(file, FORM)
    }

    /// The list of forms that a file is, a chunk `CAT `. Its name is that of its forms, or blanks.
    pub fn list(file: &'a [u8]) -> Option<Form<'a>> {
        Form::whole(file, LIST)
    }

    fn whole(file: &'a [u8], name: Name) -> Option<Form<'a>> {
        let mut outer = Chunks { data: file, at: 0, from: 0, is_cut: false, damage: None };
        let mut form = outer.next()?.with(name)?;
        form.chunks.is_cut = outer.damage.is_some();
        Some(form)
    }
}

/// A chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk<'a> {
    /// Its name.
    pub name: Name,
    /// Where in the file its bytes start.
    pub place: usize,
    /// Its bytes, as far as they are there.
    pub data: &'a [u8],
}

impl<'a> Chunk<'a> {
    /// The form that it is, if it is one.
    pub fn form(&self) -> Option<Form<'a>> {
        self.with(FORM)
    }

    /// The chunks that are in it, if that is its name.
    fn with(&self, name: Name) -> Option<Form<'a>> {
        let (name, _) = self.data.split_first_chunk().filter(|_| self.name == name)?;
        Some(Form {
            name: *name,
            chunks: Chunks { data: self.data, at: 4, from: self.place, is_cut: false, damage: None },
        })
    }
}

/// Goes through chunks that follow each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunks<'a> {
    data: &'a [u8],
    at: usize,
    /// Where in the file `data` starts.
    from: usize,
    /// There should be more behind the last byte.
    is_cut: bool,
    damage: Option<usize>,
}

impl Chunks<'_> {
    /// Where in the file a chunk is cut off, or something stands that is none, if there was such a place up to now.
    pub fn damage(&self) -> Option<usize> {
        self.damage
    }

    /// Goes on as if the last chunk had this length. Some programs write a wrong one, and say the right one elsewhere.
    pub fn go_on_behind(&mut self, last: &Chunk<'_>, len: usize) {
        self.at = last.place - self.from + len.next_multiple_of(2);
        self.damage = self.damage.filter(|&place| place + HEAD != last.place);
    }
}

impl<'a> Iterator for Chunks<'a> {
    type Item = Chunk<'a>;

    fn next(&mut self) -> Option<Chunk<'a>> {
        let place = self.from + self.at;
        let Some(rest) = self.data.get(self.at..).filter(|rest| !rest.is_empty()) else {
            self.damage = self.damage.or(self.is_cut.then_some(self.from + self.data.len()));
            return None;
        };
        let head = rest.split_at_checked(HEAD).filter(|(head, _)| is_name(head));
        let Some((head, rest)) = head else {
            self.damage = self.damage.or(Some(place));
            self.at = self.data.len();
            return None;
        };
        let len = u32::from_be_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if len > rest.len() {
            self.damage = self.damage.or(Some(place));
        }
        let data = &rest[..len.min(rest.len())];
        self.at += HEAD + data.len() + data.len() % 2;
        Some(Chunk { name: [head[0], head[1], head[2], head[3]], place: place + HEAD, data })
    }
}

fn is_name(head: &[u8]) -> bool {
    head[..4].iter().all(|byte| matches!(byte, b' '..=b'~'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = [&name[..], &(data.len() as u32).to_be_bytes(), data].concat();
        out.resize(out.len().next_multiple_of(2), 0);
        out
    }

    #[test]
    fn chunks_in_chunks() {
        let inner = chunk(b"FORM", &[&b"GTIP"[..], &chunk(b"LINE", b"xy")].concat());
        let file =
            chunk(b"FORM", &[&b"WOWO"[..], &chunk(b"TEXT", b"odd"), &inner, &chunk(b"WPAG", b"")].concat());
        let mut form = Form::of(&file).expect("a form");
        assert_eq!(form.name, *b"WOWO");
        let all: Vec<_> = form.chunks.by_ref().collect();
        let found: Vec<_> = all.iter().map(|chunk| (chunk.name, chunk.place)).collect();
        assert_eq!(found, [(*b"TEXT", 20), (*b"FORM", 32), (*b"WPAG", 54)]);
        assert_eq!((all[0].data, all[2].data), (&b"odd"[..], &b""[..]));
        assert_eq!(form.chunks.damage(), None);
        assert_eq!(all[0].form(), None);
        let inside = all[1].form().expect("a form");
        assert_eq!(inside.name, *b"GTIP");
        assert_eq!(inside.chunks.collect::<Vec<_>>(), [Chunk { name: *b"LINE", place: 44, data: b"xy" }]);
    }

    #[test]
    fn a_length_that_is_wrong() {
        let mut long = chunk(b"TEXT", b"odd");
        long[5] = 0x75;
        let file = chunk(b"FORM", &[&b"SWRT"[..], &long, &chunk(b"PAGE", b"xy")].concat());
        let mut chunks = Form::of(&file).expect("a form").chunks;
        let first = chunks.next().expect("a chunk");
        assert_eq!((first.data.len(), chunks.damage()), (14, Some(12)));
        chunks.go_on_behind(&first, 3);
        assert_eq!(chunks.next(), Some(Chunk { name: *b"PAGE", place: 32, data: b"xy" }));
        assert_eq!((chunks.next(), chunks.damage()), (None, None));
    }

    #[test]
    fn as_far_as_it_goes() {
        let file =
            chunk(b"FORM", &[&b"WORD"[..], &chunk(b"TEXT", b"some text"), &chunk(b"PAGE", b"")].concat());
        let read = |file: &[u8]| {
            let mut chunks = Form::of(file)?.chunks;
            let all: Vec<_> = chunks.by_ref().map(|chunk| chunk.data.to_vec()).collect();
            Some((all, chunks.damage()))
        };
        assert_eq!(read(&file), Some((vec![b"some text".to_vec(), Vec::new()], None)));
        // Cut off in the text, between two chunks, in the head of a chunk, and in the name of the form.
        assert_eq!(read(&file[..24]), Some((vec![b"some".to_vec()], Some(12))));
        assert_eq!(read(&file[..30]), Some((vec![b"some text".to_vec()], Some(30))));
        assert_eq!(read(&file[..34]), Some((vec![b"some text".to_vec()], Some(30))));
        assert_eq!(read(&file[..11]), None);
        // Something that is no chunk.
        let mut other = file.clone();
        other[30] = 0;
        assert_eq!(read(&other), Some((vec![b"some text".to_vec()], Some(30))));
        assert_eq!(read(b"FURM\0\0\0\x04WORD"), None);
    }
}
