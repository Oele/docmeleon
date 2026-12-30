//! The styles, for paragraphs and for letters.

use std::rc::Rc;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::charset;
use docmeleon_text::{CharProps, Document, ParaProps, Style, StyleId, StyleKind};

use crate::bytes::{nth, wide_text, word};
use crate::file::{File, Version, id};
use crate::formats::{Formats, Look, plain_chars, plain_paras};
use crate::letters::Script;

/// A style as the file has it.
#[derive(Clone, Debug)]
struct Entry {
    name: String,
    based_on: u16,
    next: u16,
    /// One that the program has by itself and does not show.
    is_hidden: bool,
    /// The number of its format, or of its look if it is for letters.
    format: u16,
    /// Of one for letters, which things it says.
    parts: u32,
}

/// A style as text needs it.
#[derive(Clone, Debug)]
pub(crate) struct Known {
    pub(crate) id: StyleId,
    /// All that it comes to.
    pub(crate) full: Rc<(CharProps, ParaProps)>,
}

/// What a style for letters says.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Said {
    pub(crate) id: StyleId,
    pub(crate) look: Look,
    pub(crate) parts: u32,
}

/// The styles of a file, and those of them that are in the document.
#[derive(Debug, Default)]
pub(crate) struct Styles {
    all: Vec<Entry>,
    known: Vec<Option<Known>>,
    letters: Vec<Entry>,
    known_letters: Vec<Option<StyleId>>,
}

impl Styles {
    /// Reads all, and puts those that the program shows in the document.
    pub(crate) fn new(
        file: &File<'_>,
        formats: &Formats<'_>,
        document: &mut Document,
        budget: &mut Budget,
    ) -> Result<Styles, Error> {
        let all = entries(file, id::STYLES, budget)?;
        let letters = entries(file, id::LETTER_STYLES, budget)?;
        let mut styles =
            Styles { known: vec![None; all.len()], known_letters: vec![None; letters.len()], all, letters };
        for number in 0..styles.all.len() {
            if !styles.all[number].is_hidden {
                styles.get(number as u16, formats, document, budget)?;
            }
        }
        for number in 0..styles.letters.len() {
            if !styles.letters[number].is_hidden {
                styles.of_letters(number as u16, formats, document, budget)?;
            }
        }
        for (number, known) in styles.known.iter().enumerate() {
            let next = styles.known.get(usize::from(styles.all[number].next)).cloned().flatten();
            if let (Some(known), Some(next)) = (known, next) {
                document.styles[known.id.0 as usize].next = Some(next.id).filter(|&next| next != known.id);
            }
        }
        Ok(styles)
    }

    /// The style with this number, and first those that it is based on. None if there is none.
    pub(crate) fn get(
        &mut self,
        number: u16,
        formats: &Formats<'_>,
        document: &mut Document,
        budget: &mut Budget,
    ) -> Result<Option<Known>, Error> {
        let mut path = Vec::new();
        let mut next = usize::from(number);
        while let Some(None) = self.known.get(next) {
            budget.work(1 + path.len())?;
            if path.contains(&next) {
                break;
            }
            path.push(next);
            next = self.all[next].based_on.into();
        }
        for at in path.into_iter().rev() {
            let entry = &self.all[at];
            let stand = formats.stand(entry.format).unwrap_or_default();
            let (chars, _) = formats.chars(&formats.look(stand.look), Script::Latin);
            let (paras, _) = formats.paras(&stand);
            budget.memory(
                2 * size_of::<(CharProps, ParaProps)>() + size_of::<Style>() + 2 * entry.name.len(),
            )?;
            // One that is based on itself is based on none, and so is the last one of a circle.
            let base = self.known.get(usize::from(entry.based_on)).cloned().flatten();
            let below = base.as_ref().map(|base| Rc::clone(&base.full)).unwrap_or_default();
            let style = Style {
                name: entry.name.clone(),
                based_on: base.map(|base| base.id),
                chars: chars.beyond(&below.0, &plain_chars()),
                paras: paras.beyond(&below.1, &plain_paras()),
                ..Style::default()
            };
            document.styles.push(style);
            let id = StyleId(document.styles.len() as u32 - 1);
            self.known[at] = Some(Known { id, full: Rc::new((chars, paras)) });
        }
        Ok(self.known.get(usize::from(number)).cloned().flatten())
    }

    /// The style for letters with this number. The first one is that of all other letters, which is none.
    pub(crate) fn of_letters(
        &mut self,
        number: u16,
        formats: &Formats<'_>,
        document: &mut Document,
        budget: &mut Budget,
    ) -> Result<Option<Said>, Error> {
        let at = usize::from(number);
        let Some(entry) = self.letters.get(at).filter(|_| at > 0) else { return Ok(None) };
        let look = formats.look(entry.format);
        let id = match self.known_letters[at] {
            Some(id) => id,
            None => {
                budget.memory(size_of::<Style>() + entry.name.len())?;
                let mut said = Look::default();
                Formats::parts(entry.parts).for_each(|part| _ = said.copy(part, &look));
                // What it does not say is as in one that says nothing.
                let (nothing, _) = formats.chars(&Look::default(), Script::Latin);
                let (chars, _) = formats.chars(&said, Script::Latin);
                let chars = chars.without(&nothing);
                let kind = StyleKind::Character;
                document.styles.push(Style { name: entry.name.clone(), kind, chars, ..Style::default() });
                let id = StyleId(document.styles.len() as u32 - 1);
                self.known_letters[at] = Some(id);
                id
            }
        };
        Ok(Some(Said { id, look, parts: entry.parts }))
    }
}

/// The entries of a table with styles.
fn entries(file: &File<'_>, id: u16, budget: &mut Budget) -> Result<Vec<Entry>, Error> {
    /// In the bits of a style.
    const IS_HIDDEN: u16 = 0x2000;
    let (table, version) = (file.table(id), file.version());
    let is_for_letters = id == id::LETTER_STYLES;
    // How long an entry is, and the name in it.
    let (len, name) = match (version.is_wide(), is_for_letters) {
        (true, true) => (524, 508),
        (true, false) => (528, 508),
        (false, true) => (38, 24),
        (false, false) => (42, 24),
    };
    let entries = table.data.chunks_exact(len).take(table.count.into());
    budget.memory(entries.len() * (size_of::<Entry>() + size_of::<Option<Known>>() + name))?;
    budget.work(entries.len() * len)?;
    // The last version has a word more before what follows.
    let more = usize::from(version == Version::Seventh);
    let entry = |record: &[u8]| {
        let (text, rest) = record.split_at(name);
        let text = if version.is_wide() {
            wide_text(text)
        } else {
            let text = text.split(|&byte| byte == 0).next().unwrap_or_default();
            charset::decode(charset::WINDOWS_WEST, text).into_owned()
        };
        // One for paragraphs has a word more before its bits, and one for letters has the things that it says at its end.
        let bits = 2 + more + usize::from(!is_for_letters);
        let format = bits + 1;
        let parts = 2 * if version.is_wide() { 6 } else { 5 };
        let parts = u32::from(word(rest, parts)) | u32::from(word(rest, parts + 2)) << 16;
        Entry {
            name: text.trim().to_owned(),
            based_on: nth(rest, 0),
            next: nth(rest, 1),
            is_hidden: nth(rest, bits) & IS_HIDDEN != 0,
            format: nth(rest, format),
            parts: if parts == u32::MAX { 0 } else { parts },
        }
    };
    Ok(entries.map(entry).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_by_their_bits() {
        let parts: Vec<u16> = Formats::parts(0x0104).collect();
        assert_eq!(parts, [3, 9]);
    }
}
