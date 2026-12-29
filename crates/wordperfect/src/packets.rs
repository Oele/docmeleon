//! What is in the packets of the prefix: fonts, the summary, styles and codes before the text.

use crate::codes::{Code, codes};
use crate::file::{Parts, Version};

/// Kinds of packets.
pub(crate) const SUMMARY: u16 = 1;
const OLD_FONTS: u16 = 2;
pub(crate) const FIRST_CODES: u16 = 3;
pub(crate) const FONT_NAMES: u16 = 7;
/// The printer, and the font that a document starts with.
pub(crate) const PRINTER: u16 = 12;
pub(crate) const FONTS: u16 = 15;
/// The kinds of packets that are styles.
pub(crate) const STYLES: std::ops::RangeInclusive<u16> = 0x100..=0x1ff;

/// How long a font is in the packet with fonts.
const FONT: usize = 86;
/// More than any name of a font has. Damaged ones may go on up to the end of the file.
const LONGEST_NAME: usize = 200;
/// How long a style is before its codes.
const STYLE: usize = 88;

/// The bits of what a font looks like.
pub(crate) const SMALL_CAPS: u8 = 1;
pub(crate) const SHADOW: u8 = 2;
pub(crate) const OUTLINE: u8 = 4;
pub(crate) const ITALIC: u8 = 8;
/// Its letters are not all as wide.
pub(crate) const PROPORTIONAL: u8 = 16;
/// The weight, and what it is at least of a bold font.
pub(crate) const WEIGHT: u8 = 0xe0;
pub(crate) const DEMI_BOLD: u8 = 0x60;

/// WordPerfect's names for languages, and those of today.
pub(crate) const LANGUAGES: [(&[u8; 2], &str); 26] = [
    (b"CA", "ca-ES"),
    (b"HR", "hr-HR"),
    (b"CZ", "cs-CZ"),
    (b"DK", "da-DK"),
    (b"NL", "nl-NL"),
    (b"OZ", "en-AU"),
    (b"UK", "en-GB"),
    (b"US", "en-US"),
    (b"SU", "fi-FI"),
    (b"CF", "fr-CA"),
    (b"FR", "fr-FR"),
    (b"GA", "gl-ES"),
    (b"DE", "de-DE"),
    (b"SD", "de-CH"),
    (b"GR", "el-GR"),
    (b"MA", "hu-HU"),
    (b"IS", "is-IS"),
    (b"IT", "it-IT"),
    (b"NO", "nb-NO"),
    (b"BR", "pt-BR"),
    (b"PO", "pt-PT"),
    (b"RU", "ru-RU"),
    (b"SL", "sk-SK"),
    (b"ES", "es-ES"),
    (b"SV", "sv-SE"),
    (b"YK", "uk-UA"),
];

fn word(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

/// What is before the first zero.
fn string(data: &[u8]) -> &[u8] {
    data.split(|&byte| byte == 0).next().unwrap_or_default()
}

/// What is before the first zero of a text. A character that ASCII does not have may have one in its code, and that ends nothing.
pub(crate) fn before_zero(text: &[u8]) -> &[u8] {
    let end = codes(text).find(|(_, code)| *code == Code::Stray(0));
    &text[..end.map_or(text.len(), |(at, _)| at)]
}

/// A font in the list of those that a document has. There may be some after the last that is used, with nonsense in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Font<'a> {
    /// Its name, as the printer's file has it: "CG Times Bold (Scalable)".
    pub name: &'a [u8],
    /// How large it is, in 3600ths of an inch.
    pub size: u16,
    /// How wide its letters are, in 1200ths of an inch: of each if all are as wide, or of a usual one.
    pub width: u16,
    /// What it looks like: 1 small capitals, 2 a shadow, 4 an outline, 8 italic, 16 letters of different widths, and the
    /// weight in the upper three bits, 2 for normal and 4 for bold.
    pub flags: u8,
    /// A number made of what it looks like, that a code for a font repeats.
    pub check: u16,
    /// What kind of letters it has: a bit for each kind of serifs, for script, for letters that are for titles, and more.
    pub shape: [u8; 3],
    /// A number made of the name of its family.
    pub family: u8,
    /// Which font is taken for each of the sixteen attributes; more than there are for none.
    pub for_attributes: [u8; 16],
}

/// A style: codes that are put in before and after a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style<'a> {
    /// Its name.
    pub name: &'a [u8],
    /// What it is for, in words.
    pub about: &'a [u8],
    /// Bit 0: it has codes after the text too. Bits 6 and 7: what the Enter key does.
    pub kind: u8,
    /// Its number, which codes in the text give.
    pub number: u8,
    /// The codes before the text.
    pub before: &'a [u8],
    /// The codes after it.
    pub after: &'a [u8],
}

/// What a document says of itself. Every text is as [`codes`](crate::codes) reads it, and empty if it is not said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary<'a> {
    /// When it was made, as text.
    pub date: &'a [u8],
    /// Its name.
    pub name: &'a [u8],
    /// What kind of document it is.
    pub kind: &'a [u8],
    /// What it is about.
    pub subject: &'a [u8],
    /// Who wrote it.
    pub author: &'a [u8],
    /// Who typed it.
    pub typist: &'a [u8],
    /// A summary, or remarks.
    pub remarks: &'a [u8],
    /// An account.
    pub account: &'a [u8],
    /// Keywords.
    pub keywords: &'a [u8],
}

impl Parts<'_> {
    /// The data of the first packet of a kind.
    pub fn packet(&self, kind: u16) -> Option<&[u8]> {
        self.packets.iter().find(|packet| packet.kind == kind).map(|packet| &packet.data[..])
    }

    /// The codes that hold before the text starts.
    pub fn first_codes(&self) -> &[u8] {
        self.packet(FIRST_CODES).unwrap_or_default()
    }

    /// The fonts, by the numbers that codes give them. WordPerfect 5.0 and 5.1 have lists of their own, and a file may have both.
    pub fn fonts(&self, version: Version) -> Vec<Font<'_>> {
        let names = self.packet(FONT_NAMES).unwrap_or_default();
        let old = self.packet(OLD_FONTS).map(|data| (data, Version::V50));
        let new = self.packet(FONTS).map(|data| (data, Version::V51));
        let list = if version == Version::V50 { old.or(new) } else { new.or(old) };
        let Some((data, kind)) = list else { return Vec::new() };
        // The description of a font starts after what WordPerfect works out for itself. A code has a byte for the number.
        data.as_chunks::<FONT>()
            .0
            .iter()
            .take(1 << u8::BITS)
            .map(|font| {
                let (check, about) = if kind == Version::V50 { (24, 26) } else { (21, 23) };
                let size = word(font, if kind == Version::V50 { 22 } else { about + 24 });
                let name = names.get(usize::from(word(font, 18).unwrap_or(0))..).unwrap_or_default();
                let name = &name[..name.len().min(LONGEST_NAME)];
                Font {
                    name: string(name),
                    size: size.unwrap_or(0),
                    width: word(font, about + 2).unwrap_or(0),
                    flags: font[about + 15],
                    check: word(font, check).unwrap_or(0),
                    shape: [font[about + 12], font[about + 13], font[about + 14]],
                    family: font[about + 16],
                    for_attributes: std::array::from_fn(|i| font[50 + i]),
                }
            })
            .collect()
    }

    /// The styles.
    pub fn styles(&self) -> impl Iterator<Item = Style<'_>> {
        self.packets.iter().filter(|packet| STYLES.contains(&packet.kind)).filter_map(|packet| {
            let (head, codes) = packet.data.split_at_checked(STYLE)?;
            let len = |at: usize| usize::from(word(head, at).unwrap_or(0));
            let (before, rest) = codes.split_at(len(78).min(codes.len()));
            Some(Style {
                name: string(&head[..21]),
                kind: head[21],
                about: string(&head[22..77]),
                number: head[77],
                before,
                after: &rest[..len(82).min(rest.len())],
            })
        })
    }

    /// What the document says of itself.
    pub fn summary(&self) -> Option<Summary<'_>> {
        let data = self.packet(SUMMARY)?;
        // WordPerfect 5.1 has more, and marks it with its last byte. It keeps that of 5.0 as it was if nobody changed it.
        let is_new = data.last() == Some(&0xff);
        let mut rest = data;
        let mut next = || {
            let text = before_zero(rest);
            rest = rest.get(text.len() + 1..).unwrap_or_default();
            text
        };
        let mut summary = Summary { date: next(), ..Summary::default() };
        if is_new {
            // The name has always the same length, and no zero after it.
            let both = next();
            (summary.name, summary.kind) = both.split_at(both.len().min(68));
        } else {
            summary.name = next();
        }
        (summary.subject, summary.author, summary.typist, summary.remarks) = (next(), next(), next(), next());
        if is_new {
            (summary.account, summary.keywords) = (next(), next());
        }
        let Summary { date, name, kind, subject, author, typist, remarks, account, keywords } = &mut summary;
        for text in [date, name, kind, subject, author, typist, remarks, account, keywords] {
            *text = text.trim_ascii_end();
        }
        Some(summary)
    }
}
