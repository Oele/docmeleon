//! What stands in a text besides letters: links, numbers of pages, dates, pictures.

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::bitmap::Bitmap;
use docmeleon_text::{
    Bookmark, Field, FieldKind, Inline, InlineKind, Picture, PictureId, PictureKind, PlacedPicture,
};

use crate::file::Tag;
use crate::read::{Reader, shared};

/// How the program can write a date: by the numbers from 1, in the words of Word.
const DATES: [&str; 14] = [
    "d/M/yy",
    "d/M/yyyy",
    "M/d/yy",
    "M/d/yyyy",
    "d.M.yy",
    "d.M.yyyy",
    "M.d.yy",
    "M.d.yyyy",
    "d-M-yy",
    "d-M-yyyy",
    "M-d-yy",
    "M-d-yyyy",
    "d MMM yyyy",
    "MMM d yyyy",
];
const TIMES: [&str; 2] = ["H:mm", "h:mm AM/PM"];
/// How long the head of a picture of Windows is.
const METAFILE_HEAD: usize = 18;
/// How long the start of a picture is that says how large it is: for the other kind Windows' own words come behind it.
const BITMAP_SIZE: usize = 4;

/// A link that is open.
#[derive(Debug)]
pub(crate) struct Link {
    to: String,
    /// Where it begins in the paragraph.
    pub(crate) start: usize,
}

impl Reader {
    /// Takes a tag if it is a field or a link.
    pub(crate) fn about_field(&mut self, tag: &Tag<'_>) -> Result<bool, Error> {
        match tag.name() {
            b"FLD" => self.field(tag)?,
            b"HYPERLINK" => {
                self.end_link(true)?;
                let to = String::from_utf8_lossy(tag.rest());
                let to = to.strip_prefix("URL ").unwrap_or(&to).trim().trim_matches('"').to_owned();
                self.budget.memory(to.len())?;
                self.link = Some(Link { to, start: self.inlines.as_ref().map_or(0, Vec::len) });
            }
            b"/HYPERLINK" => self.end_link(true)?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Makes a field of what is in the link that is open. If the link itself does not end, it goes on in the next paragraph.
    pub(crate) fn end_link(&mut self, is_end: bool) -> Result<(), Error> {
        let Some(link) = &mut self.link else { return Ok(()) };
        if let Some(inlines) = &mut self.inlines
            && link.start < inlines.len()
        {
            self.budget.memory(link.to.len() + size_of::<Inline>())?;
            let result = inlines.split_off(link.start);
            let kind = FieldKind::Link(link.to.clone());
            inlines.push(Inline::new(InlineKind::Field(Field { kind, result })));
        }
        if is_end {
            self.link = None;
        } else {
            link.start = 0;
        }
        Ok(())
    }

    fn field(&mut self, tag: &Tag<'_>) -> Result<(), Error> {
        let mut words = tag.words();
        let kind = words.next().unwrap_or_default();
        let number = words.next().unwrap_or_default();
        let at = number.parse::<usize>().ok().and_then(|number| number.checked_sub(1));
        // What the field is, what it shows, and whether that is all of it.
        let (kind, shown, is_whole) = match kind {
            "PGNO" => match number {
                "1" => (FieldKind::PageNumber, "1", true),
                "2" => (FieldKind::Word("PAGE \\* roman".into()), "i", true),
                "3" => (FieldKind::Word("PAGE \\* ROMAN".into()), "I", true),
                _ => (FieldKind::PageNumber, "1", false),
            },
            "DATE" => match at.and_then(|at| DATES.get(at)) {
                Some(look) => (FieldKind::Word(format!("DATE \\@ \"{look}\"")), "", true),
                None => (FieldKind::Date, "", false),
            },
            "TIME" => match at.and_then(|at| TIMES.get(at)) {
                Some(look) => (FieldKind::Word(format!("TIME \\@ \"{look}\"")), "", true),
                None => (FieldKind::Time, "", false),
            },
            // The place of a word that is different in each letter of many.
            "DATA" => {
                let name: String = tag.words().skip(1).collect::<Vec<_>>().join(" ").replace('"', "");
                self.budget.memory(3 * name.len())?;
                let shown = format!("«{name}»");
                return self.put_field(FieldKind::Word(format!("MERGEFIELD \"{name}\"")), &shown);
            }
            "HR" => {
                // In dots of a screen, as HTML has it.
                let dots = tag.words().nth(2).and_then(|word| word.parse().ok()).unwrap_or(1u8);
                if self.inlines.is_none() {
                    self.lose(What::Field, How::Dropped);
                }
                self.rule = self.inlines.as_ref().map(|_| Length::points(3).scaled(dots.into(), 4));
                return Ok(());
            }
            "ANCHOR" => {
                let name = String::from_utf8_lossy(tag.rest());
                let name = shared(name.trim_start_matches("ANCHOR").trim().trim_matches('"'));
                self.budget.memory(name.len())?;
                self.put(InlineKind::Bookmark(Bookmark::Start(name.clone())))?;
                return self.put(InlineKind::Bookmark(Bookmark::End(name)));
            }
            // A picture that is in a file of its own.
            "LNKGRPH" => {
                self.lose(What::Picture, How::Dropped);
                return Ok(());
            }
            // The end of a form of which the start is told.
            "ENDFORM" => return Ok(()),
            "HTMLFORM" => {
                self.lose(What::Field, How::Dropped);
                return Ok(());
            }
            // Among them the parts of forms: a box for text, a list to choose from. What stood on both sides of it stays apart.
            _ => {
                self.lose(What::Field, How::Dropped);
                return self.apart();
            }
        };
        if !is_whole {
            self.lose(What::Field, How::Approximated);
        }
        self.put_field(kind, shown)
    }

    fn put_field(&mut self, kind: FieldKind, shown: &str) -> Result<(), Error> {
        self.budget.memory(shown.len() + size_of::<Inline>())?;
        let mut result = Vec::new();
        if !shown.is_empty() {
            result.push(Inline::text(shown));
        }
        self.put(InlineKind::Field(Field { kind, result }))
    }

    /// Puts a picture in the text. `head` says how large it is, and for one kind more than that.
    pub(crate) fn picture(&mut self, tag: &Tag<'_>, head: &[u8], data: &[u8]) -> Result<(), Error> {
        let word = |bytes: &[u8], at: usize| {
            bytes.get(at..at + 2).map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        };
        // A picture of Windows has its place before its size, which a document has no need for.
        let (kind, data, size) = if head.len() == BITMAP_SIZE + 14 {
            let Some(bitmap) = Bitmap::of(&head[BITMAP_SIZE..], data) else {
                self.lose(What::Picture, How::Dropped);
                return Ok(());
            };
            self.budget.memory(bitmap.dib_len())?;
            self.budget.work(bitmap.dib_len())?;
            (PictureKind::Dib, bitmap.to_dib(), 0)
        } else {
            // It says itself how long it is, in numbers of two bytes; what is behind that is nothing.
            let long = |at| Some(usize::from(word(data, at)?) | usize::from(word(data, at + 2)?) << 16);
            let len = long(6).map_or(0, |len| len.saturating_mul(2));
            let is_one = matches!(data, [1 | 2, 0, 9, 0, 0, 1 | 3, ..]) && len >= METAFILE_HEAD;
            if !is_one {
                self.lose(What::Picture, How::Dropped);
                return Ok(());
            }
            if len > data.len() {
                self.lose(What::Damage, How::Approximated);
            }
            let data = &data[..len.min(data.len())];
            self.budget.memory(data.len())?;
            (PictureKind::Wmf, data.to_vec(), 4)
        };
        let side = |at| word(head, at).filter(|&twips| twips != 0).map(|twips| Length::twips(twips.into()));
        let (width, height) = (side(size), side(size + 2));
        let id = PictureId(u32::try_from(self.document.pictures.len()).unwrap_or(u32::MAX));
        self.budget.memory(size_of::<Picture>())?;
        self.document.pictures.push(Picture { kind, data: data.into() });
        let description = description(tag).map(|text| shared(&text));
        self.put(InlineKind::Picture(PlacedPicture { width, height, description, ..PlacedPicture::new(id) }))
    }
}

/// What a tag says instead of a picture, behind `ALT`.
fn description(tag: &Tag<'_>) -> Option<String> {
    let text = docmeleon_packing::charset::decode(1252, tag.rest()).into_owned();
    let (_, text) = text.split_once(" ALT \"")?;
    let (text, _) = text.split_once('"')?;
    Some(text.replace(char::is_control, " ")).filter(|text| !text.trim().is_empty())
}
