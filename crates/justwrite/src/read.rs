//! From the blocks of a file to a document.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, Limits, Losses, Place, What};
use docmeleon_packing::charset;
use docmeleon_text::{Block, Counter, Document, Info, PictureId};

use crate::file::{File, Head};
use crate::looks::{Font, Look};
use crate::objects::Record;
use crate::parts::{DOCUMENT, Key, Kind, Parts};
use crate::story::Text;

/// Records of documents that are envelopes.
const ENVELOPE: u16 = 5;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let len = file.to_bytes().len();
    budget.work(len)?;
    budget.memory(len)?;
    let mut reader = Reader {
        budget,
        losses: Losses::new(),
        place: 0,
        document: Document::default(),
        parts: Parts::default(),
        fonts: Vec::new(),
        usual: Look::default(),
        names: None,
        counter: Counter::new(),
        read: BTreeSet::new(),
        shown: BTreeSet::new(),
        bands: BTreeMap::new(),
        pictures: BTreeMap::new(),
        texts: BTreeMap::new(),
    };
    let head = file.head();
    reader.info(&head);
    reader.blocks(file)?;
    if reader.parts.owners(DOCUMENT).is_empty() {
        return Err(Error::NoText);
    }
    reader.fonts()?;
    reader.document.sections = reader.sections(head.main)?;
    reader.what_is_left()?;
    Ok((reader.document, reader.losses))
}

pub(crate) struct Reader<'a> {
    pub(crate) budget: Budget,
    pub(crate) losses: Losses,
    /// Where the block is that is being read.
    pub(crate) place: usize,
    pub(crate) document: Document,
    pub(crate) parts: Parts<'a>,
    pub(crate) fonts: Vec<Font>,
    /// The font and the size of letters that say none.
    pub(crate) usual: Look,
    /// The object with the names of the fields of a database.
    pub(crate) names: Option<Key>,
    pub(crate) counter: Counter,
    /// The documents that were read, and those within the text or the header that is being read.
    pub(crate) read: BTreeSet<u16>,
    pub(crate) shown: BTreeSet<u16>,
    /// Headers and footers that sections share: by their number and that of the kind of the numbers of the pages, with what they cost.
    pub(crate) bands: BTreeMap<(u16, u16), (Vec<Block>, usize)>,
    pub(crate) pictures: BTreeMap<u16, Option<PictureId>>,
    pub(crate) texts: BTreeMap<(Kind, u16), Rc<Text>>,
}

impl Reader<'_> {
    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.lose_at(what, how, self.place);
    }

    pub(crate) fn lose_at(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    fn info(&mut self, head: &Head<'_>) {
        let some = |bytes: &[u8]| {
            let text = charset::decode(charset::WINDOWS_WEST, bytes).replace(char::is_control, "");
            Some(text).filter(|text| !text.is_empty())
        };
        let (author, editor) = (some(head.author), some(head.editor));
        if author.is_some() && editor.is_some() && author != editor {
            self.losses.add(What::Info, How::Dropped, Place::Document);
        }
        self.document.info = Info { author: author.or(editor), ..Info::default() };
    }

    /// Tells of texts that nothing showed: envelopes, and what the program kept of frames that are gone.
    fn what_is_left(&mut self) -> Result<(), Error> {
        for (id, place) in self.parts.owners(DOCUMENT) {
            if self.read.contains(&id) {
                continue;
            }
            self.place = place;
            let Some(record) = self.data((DOCUMENT, id, 1))? else { continue };
            let record = Record::of(&record);
            let text = self.text(record.text)?;
            if text.letters.iter().any(|&byte| byte > b' ') {
                let what = if record.kind == ENVELOPE { What::Own } else { What::Object };
                self.lose_at(what, How::Dropped, place);
            }
        }
        Ok(())
    }
}
