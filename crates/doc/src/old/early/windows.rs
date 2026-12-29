//! What only the files of Word 1 and 2 for Windows have: a list of their fonts, and places with names.

use docmeleon_core::{Budget, Error};
use docmeleon_packing::{charset, windows_font};
use docmeleon_text::Info;

use super::{Early, SETTINGS};
use crate::bytes::{part, word};
use crate::fib::{Kind, table};
use crate::old::letters::page_of_charset;
use crate::old::page_of_font;
use crate::records::Font;

/// A place in the list of tables for the title of the document and the like. Nothing else here asks for that one.
pub(super) const TITLES: usize = 32;
/// Where the settings of Word 1 say how large pages and their margins are. In Word 2 the sections say that.
pub(super) const PAGES: usize = 10;
/// So much stands there: all of [`mac::PAGES`](super::mac::PAGES), and the distance of the usual tab stops.
const OF_PAGES: usize = 14;
/// The character for the number of a note.
pub(super) const NUMBER_OF_NOTE: u8 = 2;
/// The number of the character set of fonts whose letters are signs.
const SIGNS: u8 = 2;
/// The fonts that come before those of the file in Word 1: the usual ones of Windows of that time, with what the list says of others.
const FIRST_FONTS: [(&str, u8); 3] = [("Tms Rmn", 0x12), ("Symbol", 0x12), ("Helv", 0x22)];
/// English as in the United States.
const USUAL_LANGUAGE: u16 = 0x409;

/// The language of a file, by its number in Windows. Word 1 has another number there.
pub(super) fn language(kind: Kind, main: &[u8]) -> u16 {
    if kind == Kind::Windows2 { word(main, 6).unwrap_or(0) } else { USUAL_LANGUAGE }
}

/// How many pages the head of a file says there are with looks of characters or of paragraphs.
pub(super) fn pages(kind: Kind, main: &[u8], which: usize) -> usize {
    let at = match kind {
        Kind::Windows1 => 0x136,
        Kind::Windows2 => 0x142,
        _ => return 0,
    };
    word(main, at + if which == table::PARAS { 2 } else { 0 }).unwrap_or(0).into()
}

impl Early<'_> {
    /// The fonts of the file.
    pub(super) fn fonts(&mut self, budget: &mut Budget) -> Result<(), Error> {
        if self.kind == Kind::Windows1 {
            FIRST_FONTS.into_iter().for_each(|(name, says)| self.put_font(name.to_owned(), says, 0));
        }
        let range = self.maker.whole(table::FONTS);
        budget.work(range.len())?;
        budget.memory(2 * range.len())?;
        // What stands before the name: how wide its letters are and of which family, and in Word 2 its character set.
        let before = if self.kind == Kind::Windows1 { 1 } else { 2 };
        // The length of all of it, with these two bytes.
        let mut at = range.start + 2;
        while let Some(&size) = self.maker.records.main[..range.end].get(at) {
            let size = usize::from(size);
            let font = part(&self.maker.records.main[..range.end], at + 1, size);
            at += 1 + size;
            // Word 1 can have a zero behind the last one.
            if size == 0 && at >= range.end {
                break;
            }
            budget.memory(size_of::<Font>())?;
            let says = font.first().copied().unwrap_or(0);
            let set = font.get(1).copied().filter(|_| before == 2).unwrap_or(0);
            let name = font.get(before..).unwrap_or_default();
            let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
            let name = charset::decode(page_of_charset(set).unwrap_or(self.maker.letters.usual), name);
            self.put_font(name.trim().to_owned(), says, set);
        }
        Ok(())
    }

    fn put_font(&mut self, name: String, says: u8, set: u8) {
        let charset = if windows_font::has_signs(&name) { SIGNS } else { set };
        self.maker.letters.pages.push(page_of_font(charset, &name, false));
        let (family, pitch) = (says >> 4 & 7, says & 3);
        self.maker.records.fonts.push(Font { name, charset, family, pitch, other: String::new() });
    }

    /// Places with names, and the fields. They are as later on, but of a place it says only where its end is in the other list.
    pub(super) fn places(&mut self, budget: &mut Budget) -> Result<(), Error> {
        self.maker.place_names(budget)?;
        self.maker.copy(
            &[table::PLACE_ENDS, table::FIELDS, table::FIELDS_IN_BANDS, table::FIELDS_IN_FOOTNOTES],
            budget,
        )?;
        let range = self.maker.whole(table::PLACE_STARTS);
        budget.memory(2 * range.len())?;
        let bytes = &self.maker.records.main[range];
        let count = bytes.len().saturating_sub(4) / 6;
        let (places, ends) = bytes.split_at(bytes.len().min(4 * (count + 1)));
        let from = self.maker.table.len();
        self.maker.table.extend(places);
        for &[low, high] in ends.as_chunks::<2>().0 {
            self.maker.table.extend([low, high, 0, 0]);
        }
        self.maker.put_table(table::PLACE_STARTS, from);
        Ok(())
    }

    /// What the document says of its notes, its headers and its tab stops, as Word 6 has that: Word 1 has its pages between that. Gives
    /// the bits for the lines before notes.
    pub(super) fn settings_of_windows(&mut self) -> u8 {
        let own = self.maker.whole(table::SETTINGS);
        let mut own = self.main()[own].to_vec();
        if self.kind == Kind::Windows1 && own.len() >= PAGES + OF_PAGES {
            own.drain(PAGES..PAGES + OF_PAGES);
        }
        own.resize(SETTINGS, 0);
        // The first number of endnotes, which there are none of.
        own[52] = 1 << 2;
        let from = self.maker.table.len();
        self.maker.table.extend(&own);
        self.maker.put_table(table::SETTINGS, from);
        own[1]
    }

    /// The title and the like: strings with their length before each.
    pub(super) fn info_of_windows(&mut self) -> Info {
        let range = self.maker.whole(TITLES);
        let texts = &self.main()[range];
        let mut at = 2;
        let mut next = || {
            let len = usize::from(*texts.get(at)?);
            let text = charset::decode(self.maker.letters.usual, part(texts, at + 1, len));
            at += 1 + len;
            Some(text.trim().to_owned()).filter(|text| !text.is_empty())
        };
        let [_, _template, title, subject, keywords, comment, author] = [(); 7].map(|()| next());
        Info { title, subject, author, keywords, comment }
    }
}

/// The number that Word 97 has for a style of Word's own. The order is that of Word 97 counted down, but for what came later: the
/// indent, headings, the text of footnotes, their numbers, header, footer, the heading of an index, line number, seven for an index,
/// eight for a table of contents, and the text and the marks of comments.
pub(super) fn style(number: u8) -> Option<u16> {
    let number = u16::from(number);
    Some(match number {
        0 => 0,
        255 => 28,
        246..=254 => 255 - number,
        245 => 29,
        244 => 38,
        243 => 31,
        242 => 32,
        241 => 33,
        240 => 40,
        233..=239 => 249 - number,
        225..=232 => 251 - number,
        224 => 30,
        223 => 39,
        _ => return None,
    })
}
