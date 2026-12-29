//! What a reader or a writer left out or changed, as data: the program that uses the library says it in its own words.

/// What was lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum What {
    /// A part of the file that is damaged.
    Damage,
    /// Characters.
    Character,
    /// How characters look.
    CharacterFormat,
    /// How paragraphs stand.
    ParagraphFormat,
    /// Fonts.
    Font,
    /// Languages of text.
    Language,
    /// The title, the author and the like.
    Info,
    /// Styles.
    Style,
    /// Numbers and bullets of lists.
    List,
    /// Pages, margins, columns and how sections start.
    Section,
    /// Headers and footers.
    Header,
    /// Tables, rows and cells.
    Table,
    /// Footnotes and endnotes.
    Note,
    /// Pictures.
    Picture,
    /// What pictures and the like show, in words.
    Description,
    /// Fields.
    Field,
    /// Drawings, text boxes and objects of other programs.
    Object,
    /// Bookmarks.
    Bookmark,
    /// Comments.
    Comment,
    /// Changes that were tracked.
    Revision,
    /// What belongs to another format only.
    Own,
    /// Something that the reader does not know.
    Unknown,
}

/// What became of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum How {
    /// It is gone.
    Dropped,
    /// Something else stands in its place.
    Replaced,
    /// It is nearly the same.
    Approximated,
}

/// Where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// So many bytes into the file, when reading.
    Byte(u64),
    /// In the paragraph with this number, counted from 0 in the order of writing.
    Paragraph(u64),
    /// In the document as a whole.
    Document,
}

/// One kind of loss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loss {
    /// What was lost.
    pub what: What,
    /// What became of it.
    pub how: How,
    /// How often.
    pub count: u32,
    /// Where it was first.
    pub first: Place,
}

/// All losses of reading or writing a file: one for each pair of [`What`] and [`How`], so that there are never many.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Losses(Vec<Loss>);

impl Losses {
    /// None.
    pub fn new() -> Losses {
        Losses::default()
    }

    /// Counts one more.
    pub fn add(&mut self, what: What, how: How, place: Place) {
        match self.0.binary_search_by_key(&(what, how), |loss| (loss.what, loss.how)) {
            Ok(at) => self.0[at].count = self.0[at].count.saturating_add(1),
            Err(at) => self.0.insert(at, Loss { what, how, count: 1, first: place }),
        }
    }

    /// Counts those of another list too, after these.
    pub fn append(&mut self, other: &Losses) {
        for loss in &other.0 {
            match self.0.binary_search_by_key(&(loss.what, loss.how), |own| (own.what, own.how)) {
                Ok(at) => self.0[at].count = self.0[at].count.saturating_add(loss.count),
                Err(at) => self.0.insert(at, *loss),
            }
        }
    }

    /// Whether nothing was lost.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How often this was lost, in whatever way.
    pub fn count(&self, what: What) -> u32 {
        self.0.iter().filter(|loss| loss.what == what).fold(0, |sum, loss| sum.saturating_add(loss.count))
    }

    /// All of them, in the order of [`What`].
    pub fn iter(&self) -> impl Iterator<Item = &Loss> {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_entry_for_a_kind() {
        let mut losses = Losses::new();
        for n in 5..1000 {
            losses.add(What::Table, How::Dropped, Place::Byte(n));
            losses.add(What::Character, How::Replaced, Place::Byte(n + 1));
        }
        losses.add(What::Table, How::Replaced, Place::Document);
        let kinds: Vec<_> = losses.iter().map(|l| (l.what, l.how, l.count, l.first)).collect();
        assert_eq!(
            kinds,
            [
                (What::Character, How::Replaced, 995, Place::Byte(6)),
                (What::Table, How::Dropped, 995, Place::Byte(5)),
                (What::Table, How::Replaced, 1, Place::Document),
            ]
        );
        assert_eq!(losses.count(What::Table), 996);
    }
}
