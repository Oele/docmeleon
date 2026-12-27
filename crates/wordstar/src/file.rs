//! The parts of a file: a header, the text, and the styles that the text uses.
//!
//! Only version 5 and later have the header and the styles. Files of version 4 and older are nothing but text, and nothing in them says
//! whose they are: [`version`] goes by what is in them.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits, What};

use crate::codes::{AROUND, Code, END, LETTER_END, LETTER_START, SEQUENCE, codes, put_sequence, sequence};
use crate::dots;

/// How long the header is, and its data.
const HEADER: usize = 128;
const HEADER_DATA: usize = HEADER - AROUND;
/// The index of the styles and other blocks start at a multiple of this.
const SECTOR: usize = 128;

/// How long the start of the index is, the start of a block of it, an entry, and a style.
const INDEX: usize = 13;
const BLOCK: usize = 5;
const ENTRY: usize = 33;
const STYLE: usize = 102;
/// How long the name of a style is.
const NAME: usize = 24;
/// How many entries a block has at most, and how long a block is.
const ENTRIES: usize = 14;
const PAGE: usize = 512;
/// How many styles a block has.
const STYLES: usize = 5;

/// What stands for a measure or a font that is not said.
pub const INHERITED: u16 = 0xffff;

/// Which programs a file is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Version {
    /// WordStar 3 and 4, for DOS and CP/M. Such a file has no header.
    Old,
    /// WordStar 5.0.
    V50,
    /// WordStar 5.5.
    V55,
    /// WordStar 6.0.
    V60,
    /// WordStar 7.0, or one that says it is later.
    V70,
}

/// A file, of which only the start is looked at; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
    version: Version,
}

/// What is in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parts<'a> {
    /// Which programs it is of.
    pub version: Version,
    /// The name of the printer's driver, at most eight letters.
    pub driver: Cow<'a, [u8]>,
    /// The text, for [`codes`](crate::codes).
    pub text: Cow<'a, [u8]>,
    /// The styles, by their numbers. One that is not used has no name.
    pub styles: Vec<Style>,
    /// How many things in the list of styles are damaged.
    pub damaged: u32,
}

/// A font as WordStar names it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Font {
    /// How wide its letters are, in 1/1800 inch; of a font whose letters differ, about.
    pub width: u16,
    /// How high it is, in 1/1440 inch.
    pub height: u16,
    /// Its number, and bits that say what kind it is.
    pub typestyle: u16,
}

/// A paragraph style. Measures are in 1/1800 inch, and those that are not said are 0xfffe or more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// Its name, in the PC's set of characters.
    pub name: Vec<u8>,
    /// Its font, if it says one.
    pub font: Option<Font>,
    /// Where the text begins.
    pub left: Option<u16>,
    /// Where it ends.
    pub right: Option<u16>,
    /// Where the first line begins; [`INHERITED`] for a style that says that it begins where the others do.
    pub first: Option<u16>,
    /// Its tab stops, if it says them; first those that are plain and then those for decimal points.
    pub tabs: Option<(Vec<u16>, Vec<u16>)>,
    /// 0 for lines along the left edge, 1 along both, -2 in the middle, -3 along the right one, and -1 for as before.
    pub alignment: i8,
    /// How high a line is, in 1/1440 inch.
    pub line_height: Option<u16>,
    /// Every how many lines there is one with text: 1 to 9.
    pub line_spacing: Option<u8>,
    /// The bits of what is switched on, and of what is switched off.
    pub attributes: [u16; 2],
    /// The number of its colour.
    pub color: Option<u8>,
}

/// Whether a file is a document of WordStar, or may be one of an old version.
pub fn is_wordstar(data: &[u8]) -> bool {
    version(data).is_some()
}

/// The version that a file is of. [`Version::Old`] is a careful guess: such a file does not say what it is.
pub fn version(data: &[u8]) -> Option<Version> {
    match header(data) {
        Some(0x50..=0x54) => Some(Version::V50),
        Some(0x55..=0x5f) => Some(Version::V55),
        Some(0x60..=0x6f) => Some(Version::V60),
        Some(0x70..) => Some(Version::V70),
        Some(_) => None,
        None => looks_old(data).then_some(Version::Old),
    }
}

/// The number of the version in the header, if there is one.
fn header(data: &[u8]) -> Option<u8> {
    let (0, inside) = sequence(data.get(..HEADER)?)? else { return None };
    (data[0] == SEQUENCE && inside.len() == HEADER_DATA).then(|| inside[0])
}

/// Whether a file without a header has what only WordStar 3 and 4 make, and nothing that they do not.
fn looks_old(data: &[u8]) -> bool {
    let text = data.split(|&byte| byte == END).next().unwrap_or_default();
    // Lines that WordStar broke, words whose last letter it marked, and bytes that it does not write.
    let [mut soft, mut marked, mut strange, mut words] = [0usize; 4];
    let [mut controls, mut extended, mut lines, mut bare] = [0usize; 4];
    let is_letter = |byte: u8| byte.is_ascii_alphanumeric();
    // Also the sign after a word may have the mark.
    let is_after = |byte: Option<u8>| byte.is_none_or(|byte| !is_letter(byte & 0x7f));
    let mut before = 0;
    // Marks stand alone or two together, unless letters are of a script that has them all up there.
    let mut run = 0;
    let mut at = 0;
    while at < text.len() {
        let next = text.get(at + 1).copied();
        let byte = text[at];
        run = if byte >= 0xa1 { run + 1 } else { 0 };
        match byte {
            b'\n' if before == b'\r' => lines += 1,
            b'\n' if before == 0x8d => soft += 1,
            b'\n' => bare += 1,
            LETTER_START | 0x9b if matches!(text.get(at + 2), Some(&(LETTER_END | 0x9c))) => {
                extended += 1;
                at += 2;
            }
            // No text, or one of a later version that lost its beginning.
            0 | SEQUENCE => return false,
            0x10 | 0x15 | 0x1b | 0x1c => strange += 1,
            2 | 4 | 0x0f | 0x13 | 0x14 | 0x16 | 0x18 | 0x19 => controls += 1,
            1..0x20 | 0x8a | 0x8d | 0xa0 | 0x9e | 0x9f => {}
            0x80.. if run < 4 && matches!(byte & 0x7f, 0x21..=0x7e) && is_after(next) => marked += 1,
            0x80.. => strange += 1,
            _ => words += usize::from(is_letter(byte) && is_after(next)),
        }
        before = byte;
        at += 1;
    }
    // After the end there is at most the rest of a sector of the disk.
    let rest = &data[text.len()..];
    let has_more = rest.len() > SECTOR && rest.iter().any(|&byte| byte != END);
    if has_more || soft + lines == 0 {
        return false;
    }
    // Text in another set of characters has its strange letters in the middle of words, and other systems end lines in their way.
    if strange * 4 > soft + marked || bare * 4 > soft + lines {
        return false;
    }
    let has_marks = marked >= 3 && marked * 2 > words;
    let has_dots = dots::count(text) > 0;
    // One letter of that code at the end of a line is no sign yet.
    soft * 20 > lines && (soft > 2 || has_marks || has_dots)
        || has_marks
        || has_dots && lines > 0 && (extended > 0 || controls >= 2)
}

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn long(data: &[u8], at: usize) -> Option<usize> {
    data.get(at..at.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

impl<'a> File<'a> {
    /// Takes a file, if it is a document of WordStar.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        let version = version(data).ok_or(Error::NotThisFormat)?;
        Ok(File { data: Cow::Borrowed(data), version })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// Which programs it is of.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Takes the file apart. What is after the end of the text is left out, but for the styles.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'_>, Error> {
        self.parts_within(&mut Budget::new(limits))
    }

    pub(crate) fn parts_within(&self, budget: &mut Budget) -> Result<Parts<'_>, Error> {
        let data = &self.data[..];
        budget.work(data.len())?;
        let mut parts = Parts {
            version: self.version,
            driver: Cow::Borrowed(&[]),
            text: Cow::Borrowed(data),
            styles: Vec::new(),
            damaged: 0,
        };
        let mut index = 0;
        if self.version != Version::Old {
            let driver = &data[5..14];
            let length = driver.iter().position(|&byte| byte == 0).unwrap_or(driver.len());
            parts.driver = Cow::Borrowed(&driver[..length]);
            index = long(data, 16).unwrap_or(0);
            parts.text = Cow::Borrowed(&data[HEADER..]);
        }
        let mut all = codes(&parts.text, self.version);
        all.by_ref().for_each(drop);
        let end = all.place();
        let start = data.len() - parts.text.len();
        parts.text = Cow::Borrowed(&data[start..start + end]);
        // A file without a list has its own end there.
        if index != 0 && index != data.len() {
            match data.get(index..).filter(|_| index >= start + end) {
                Some(index) => styles(index, &mut parts, budget)?,
                None => parts.damaged += 1,
            }
        }
        Ok(parts)
    }

    /// Makes a file of its parts. Without a style there is no list of them.
    pub fn from_parts(parts: &Parts<'_>) -> Result<File<'static>, Error> {
        let number = match parts.version {
            Version::Old if parts.styles.is_empty() => {
                return Ok(File { data: Cow::Owned(parts.text.to_vec()), version: Version::Old });
            }
            Version::Old => return Err(Error::DoesNotFit(What::Style)),
            Version::V50 => 0x50,
            Version::V55 => 0x55,
            Version::V60 => 0x60,
            Version::V70 => 0x70,
        };
        let mut head = vec![0; HEADER_DATA];
        head[0] = number;
        let driver = &parts.driver[..parts.driver.len().min(8)];
        head[1..1 + driver.len()].copy_from_slice(driver);
        let sectors = (HEADER + parts.text.len()) / SECTOR + 1;
        if !parts.styles.is_empty() {
            let index = u32::try_from(sectors * SECTOR).map_err(|_| Error::DoesNotFit(What::Style))?;
            head[12..16].copy_from_slice(&index.to_le_bytes());
        }
        let mut data = Vec::with_capacity(sectors * SECTOR);
        put_sequence(0, &head, &mut data);
        data.extend(&*parts.text);
        // The rest of the last sector says that the text has ended.
        data.resize(sectors * SECTOR, END);
        if !parts.styles.is_empty() {
            put_styles(&parts.styles, number, &mut data)?;
        }
        Ok(File { data: Cow::Owned(data), version: parts.version })
    }
}

/// Reads the styles after the text. `index` is the file from where the index of them starts: every place in it counts from there.
fn styles(index: &[u8], parts: &mut Parts<'_>, budget: &mut Budget) -> Result<(), Error> {
    let (Some(&[END, _, _, _, objects]), Some(size), Some(first)) =
        (index.first_chunk(), word(index, 7), long(index, 9))
    else {
        parts.damaged += 1;
        return Ok(());
    };
    if objects == 0 {
        return Ok(());
    }
    if usize::from(size) != STYLE {
        parts.damaged += 1;
        return Ok(());
    }
    let mut block = first;
    // A list that goes round in a circle ends with the first block that is there again: blocks only come later in the file.
    loop {
        let Some(start) = index.get(block..).filter(|start| start.len() >= BLOCK) else {
            parts.damaged += 1;
            return Ok(());
        };
        for entry in start[BLOCK..].as_chunks::<ENTRY>().0.iter().take(start[0].into()) {
            budget.work(ENTRY + STYLE)?;
            budget.memory(size_of::<Style>() + NAME + 2 * 32)?;
            let name = entry[..NAME].trim_ascii_end();
            let is_used = !name.is_empty() && name.iter().any(|&byte| byte != b'?');
            let place = long(entry, NAME + 5).unwrap_or(0);
            let style =
                index.get(place..).and_then(|data| data.first_chunk::<STYLE>()).filter(|_| place != 0);
            parts.damaged += u32::from(is_used && style.is_none());
            let mut style = style.map(style_of).unwrap_or_default();
            style.name = if is_used { name.to_vec() } else { Vec::new() };
            parts.styles.push(style);
        }
        match long(start, 1).unwrap_or(0) {
            0 => break,
            next if next > block => block = next,
            _ => {
                parts.damaged += 1;
                break;
            }
        }
    }
    // The last block is filled with places for more.
    while parts.styles.last().is_some_and(|style| *style == Style::default()) {
        parts.styles.pop();
    }
    Ok(())
}

fn style_of(data: &[u8; STYLE]) -> Style {
    let at = |at: usize| u16::from_le_bytes([data[2 * at], data[2 * at + 1]]);
    let said = |at: u16| Some(at).filter(|&at| at < INHERITED - 1);
    let height = at(1);
    let [tabs, decimals] = [data[18], data[19]].map(usize::from);
    let stops: Vec<u16> = (10..42).map(at).take(tabs + decimals).collect();
    let is_said = tabs + decimals > 0 || at(10) != INHERITED;
    // After the tab stops a word, and then bytes beside words.
    let word = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    Style {
        name: Vec::new(),
        font: (at(0) != INHERITED && height > 0 && height != INHERITED).then(|| Font {
            width: at(0),
            height,
            typestyle: at(2),
        }),
        left: said(at(5)),
        right: said(at(6)),
        first: Some(at(7)).filter(|&at| at != INHERITED - 1),
        tabs: is_said.then(|| {
            let (tabs, decimals) = stops.split_at(tabs.min(stops.len()));
            (tabs.to_vec(), decimals.to_vec())
        }),
        alignment: data[86] as i8,
        line_height: Some(word(88)).filter(|&height| height != INHERITED && height != 0),
        line_spacing: Some(data[90]).filter(|lines| (1..=9).contains(lines)),
        attributes: [word(91), word(93)],
        color: Some(data[95]).filter(|&color| color != 0xff),
    }
}

/// Writes the index and the styles, in blocks of 512 bytes as WordStar has them: no list of entries and no style goes over the end of one.
fn put_styles(styles: &[Style], version: u8, out: &mut Vec<u8>) -> Result<(), Error> {
    let start = out.len();
    let blocks = styles.len().div_ceil(ENTRIES);
    let pages = blocks + styles.len().div_ceil(STYLES);
    let place = |at: usize| u32::try_from(at).map_err(|_| Error::DoesNotFit(What::Style));
    let short = |n: usize| u16::try_from(n).map_err(|_| Error::DoesNotFit(What::Style));
    out.extend([END, version]);
    out.extend(short(pages)?.to_le_bytes());
    out.push(1);
    out.extend(short(blocks * ENTRIES)?.to_le_bytes());
    out.extend((STYLE as u16).to_le_bytes());
    out.extend((INDEX as u32).to_le_bytes());
    for (number, block) in styles.chunks(ENTRIES).enumerate() {
        out.push(ENTRIES as u8);
        out.extend(place(if number + 1 < blocks { (number + 1) * PAGE } else { 0 })?.to_le_bytes());
        for entry in 0..ENTRIES {
            let own = block.get(entry).map_or(&[][..], |style| &style.name[..style.name.len().min(NAME)]);
            let mut name = [if own.is_empty() { b'?' } else { b' ' }; NAME];
            name[..own.len()].copy_from_slice(own);
            out.extend(name);
            out.extend([if own.is_empty() { 0 } else { 2 }, 0, 0, 0, 0]);
            let at = number * ENTRIES + entry;
            let at = (blocks + at / STYLES) * PAGE + at % STYLES * STYLE;
            out.extend(place(if entry < block.len() { at } else { 0 })?.to_le_bytes());
        }
        out.resize(start + (number + 1) * PAGE, END);
    }
    for (number, some) in styles.chunks(STYLES).enumerate() {
        some.iter().for_each(|style| out.extend(put_style(style)));
        out.resize(start + (blocks + number + 1) * PAGE, END);
    }
    Ok(())
}

fn put_style(style: &Style) -> [u8; STYLE] {
    let mut data = [0; STYLE];
    let mut put = |at: usize, word: u16| data[at..at + 2].copy_from_slice(&word.to_le_bytes());
    let font = style.font.unwrap_or(Font { width: INHERITED, height: INHERITED, typestyle: INHERITED });
    put(0, font.width);
    put(2, font.height);
    put(4, font.typestyle);
    for (at, measure) in [(10, style.left), (12, style.right), (14, style.first)] {
        put(at, measure.unwrap_or(INHERITED - 1));
    }
    let none = (Vec::new(), Vec::new());
    let (tabs, decimals) = style.tabs.as_ref().unwrap_or(&none);
    let tabs = &tabs[..tabs.len().min(32)];
    let decimals = &decimals[..decimals.len().min(32 - tabs.len())];
    for (at, &stop) in tabs.iter().chain(decimals).enumerate() {
        put(20 + 2 * at, stop);
    }
    if style.tabs.is_none() {
        put(20, INHERITED);
    }
    put(88, style.line_height.unwrap_or(INHERITED));
    put(91, style.attributes[0]);
    put(93, style.attributes[1]);
    (data[18], data[19]) = (tabs.len() as u8, decimals.len() as u8);
    (data[86], data[87]) = (style.alignment as u8, 0xff);
    (data[90], data[95]) = (style.line_spacing.unwrap_or(0xff), style.color.unwrap_or(0xff));
    data
}

/// Whether a text has something else than what is read as letters: used to leave out what could change the text after it.
pub(crate) fn is_harmless(line: &[u8]) -> bool {
    codes(line, Version::V55).all(|(_, code)| {
        !matches!(code, Code::Damaged | Code::Return { .. } | Code::Overprint | Code::Control(0x1b..=0x1d))
    }) && !line.contains(&END)
}
