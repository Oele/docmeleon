//! What only the files of Word 3, 4 and 5 for the Macintosh have: fonts by their numbers there, and pictures of its own kind.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::Info;

use super::{Early, FIRST_KNOWN, SETTINGS, place};
use crate::bytes::part;
use crate::fib::{Kind, table};
use crate::old::letters::{Letters, SIGN_OF_MAC};
use crate::records::Font;

/// In Word 3 the numbers of the document for its pages and its notes stand in the head: where, and how long.
pub(super) const SETTINGS_OF_3: (u32, u32) = (0xac, 0x20);
/// So much of the settings says how large pages and their margins are.
pub(super) const PAGES: usize = 14;
/// The version of Word 5, the only one that has names in its files.
const WORD_5: u16 = 0x23;
/// The style for text that goes to the printer as it is.
pub(super) const FOR_PRINTER: u8 = FIRST_KNOWN + 1;
/// The character for the number of a note.
pub(super) const NUMBER_OF_NOTE: u8 = 5;
/// The font of text that says no other: New York.
const USUAL_FONT: u16 = 2;
/// The kind that the head of a picture gets here. It has no picture behind it, but says where that is.
pub(crate) const PICTURE: u16 = 0x4d61;
/// How long the head is that Word has before a picture, with the size to show; and the one behind that, with the size of the picture.
const PICTURE_HEADS: [usize; 2] = [14, 16];

/// What is found on the way in a file of the Macintosh.
#[derive(Default)]
pub(super) struct Known {
    /// The names of fonts that the file says, by their numbers.
    names: HashMap<u16, String>,
    /// The places of the fonts that are used, by their numbers.
    fonts: HashMap<u16, u16>,
    /// Where the heads of pictures are that were made, by where these are in the file.
    pictures: HashMap<u32, u32>,
}

impl Known {
    /// The place of a font in the list of those that are used, by its number.
    pub(super) fn font(&mut self, number: u16, letters: &mut Letters, list: &mut Vec<Font>) -> u16 {
        *self.fonts.entry(number).or_insert_with(|| {
            let name = self.names.get(&number).map(String::as_str).or_else(|| mac_font::name(number));
            let name = name.unwrap_or_default().to_owned();
            let has_signs = mac_font::number(&name).is_some_and(|(number, _)| mac_font::has_signs(number));
            letters.pages.push(has_signs.then_some(1252));
            list.push(Font {
                pitch: u8::from(mac_font::is_monospaced(number) && !name.is_empty()),
                charset: if has_signs { 2 } else { 77 },
                name,
                ..Font::default()
            });
            list.len() as u16 - 1
        })
    }
}

impl Early<'_> {
    /// The place of the font of text that says no other.
    pub(super) fn usual_font(&mut self) -> u16 {
        let records = &mut self.maker.records;
        self.of_mac.font(USUAL_FONT, &mut self.maker.letters, &mut records.fonts)
    }

    /// The names of the fonts, which only Word 5 has in its files.
    pub(super) fn names(&mut self, budget: &mut Budget) -> Result<(), Error> {
        if self.maker.old.version < WORD_5 {
            return Ok(());
        }
        let main = &self.maker.records.main;
        let (at, len) = place(Kind::Mac, main, 0xc2);
        let names = part(main, at as usize, len as usize);
        budget.work(names.len())?;
        budget.memory(8 * names.len())?;
        let mut at = 2;
        while let (Some(number), Some(&len)) = (Kind::Mac.word(names, at + 2), names.get(at + 4)) {
            let name = charset::decode(charset::MAC_ROMAN, part(names, at + 5, len.into()));
            if !name.trim().is_empty() {
                self.of_mac.names.insert(number, name.trim().to_owned());
            }
            at += 5 + usize::from(len);
        }
        Ok(())
    }

    /// What the document says of its pages and its notes, as Word 6 has that. Gives the bits for the lines before notes.
    pub(super) fn settings_of_mac(&mut self) -> u8 {
        let own = self.maker.whole(table::SETTINGS);
        let own = self.main()[own].to_vec();
        let own = |at: usize| Kind::Mac.word(&own, at).unwrap_or(0);
        let bits = own(16);
        let mut new = vec![0; SETTINGS];
        let mut put = |at: usize, number: u16| new[at..at + 2].copy_from_slice(&number.to_le_bytes());
        // Whether even pages have headers of their own, and whether no line of a paragraph stands alone.
        put(0, bits >> 15 | bits >> 13 & 2);
        // Where the numbers of notes start again, and the first one.
        let notes = own(18);
        put(2, notes >> 14 | (notes & 0x3fff) << 2);
        // Whether the margins of even pages are those of odd ones in a mirror.
        put(6, own(26) >> 15 << 5);
        put(10, own(14));
        put(52, 1 << 2);
        let from = self.maker.table.len();
        self.maker.table.extend(new);
        self.maker.put_table(table::SETTINGS, from);
        bits as u8
    }

    /// Makes the head that Word 97 has for a picture, and says where it is.
    ///
    /// Word for the Macintosh has a rectangle for what is seen, and behind it for each thing in it, of which there is always one, its
    /// length, its rectangle and itself: a picture of the Macintosh without its first 512 bytes.
    pub(super) fn picture(&mut self, at: u32, budget: &mut Budget) -> Result<u32, Error> {
        if let Some(known) = self.of_mac.pictures.get(&at) {
            return Ok(*known);
        }
        budget.memory(256)?;
        let from = at as usize;
        let [first, second] = PICTURE_HEADS;
        let main = self.main();
        let of = |at: usize| Kind::Mac.word(main, from + at).map_or(0, |n| i32::from(n as i16));
        let seen = [6, 8, 10, 12].map(of);
        let whole = [8, 10, 12, 14].map(|at| of(first + at));
        let len = Kind::Mac.long(main, from + first).unwrap_or(0) as usize;
        let len = len.saturating_sub(second).min(main.len().saturating_sub(from + first + second));
        let twips = |points: i32| (20 * points).clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        let size =
            [whole[3] - whole[1], whole[2] - whole[0]].map(|points| (20 * points).clamp(0, 0xffff) as u16);
        // At the left, at the top, at the right and at the bottom.
        let cut = [seen[1] - whole[1], seen[0] - whole[0], whole[3] - seen[3], whole[2] - seen[2]].map(twips);
        let mut head = [0; 68];
        let mut put = |at: usize, bytes: &[u8]| head[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &68_u32.to_le_bytes());
        put(4, &68_u16.to_le_bytes());
        put(6, &PICTURE.to_le_bytes());
        put(14, &((from + first + second) as u32).to_le_bytes());
        put(18, &(len as u32).to_le_bytes());
        for (k, size) in size.into_iter().enumerate() {
            put(28 + 2 * k, &size.to_le_bytes());
            put(32 + 2 * k, &1000_u16.to_le_bytes());
        }
        for (k, cut) in cut.into_iter().enumerate() {
            put(36 + 2 * k, &cut.to_le_bytes());
        }
        let new = self.add(&head).start as u32;
        self.of_mac.pictures.insert(at, new);
        Ok(new)
    }

    /// The title and the like, which only Word 5 has.
    pub(super) fn info_of_mac(&self) -> Info {
        if self.maker.old.version < WORD_5 {
            return Info::default();
        }
        let main = self.main();
        let (at, len) = place(Kind::Mac, main, 0xd4);
        let texts = part(main, at as usize, len as usize);
        let mut at = 2;
        let mut next = || {
            let len = usize::from(*texts.get(at)?);
            let text = charset::decode(charset::MAC_ROMAN, part(texts, at + 1, len));
            at += 1 + len;
            Some(text.trim().to_owned()).filter(|text| !text.is_empty())
        };
        let [title, subject, author, _version, keywords] = [(); 5].map(|()| next());
        Info { title, subject, author, keywords, comment: None }
    }
}

/// The number that Word 97 has for a style of Word's own. The order is that of its list of names in the menu of Word 4: headings, the
/// text of footnotes, their numbers, header, footer, page number, line number, seven for an index, nine for a table of contents, and
/// one for what the printer is told.
pub(super) fn style(number: u8) -> Option<u16> {
    Some(match number {
        0 => 0,
        247..=255 => 256 - u16::from(number),
        246 => 29,
        245 => 38,
        244 => 31,
        243 => 32,
        242 => 41,
        241 => 40,
        234..=240 => 250 - u16::from(number),
        225..=233 => 252 - u16::from(number),
        _ => return None,
    })
}

/// What stands in the text for a sign that is not a letter: the page number, the date, the time. None for one that is not known.
pub(crate) fn sign(unit: u16) -> Option<u8> {
    unit.checked_sub(SIGN_OF_MAC).and_then(|sign| u8::try_from(sign).ok())
}
