//! From the parts of a file to a document.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, What};
use docmeleon_packing::{charset, mac_font};
use docmeleon_text::*;

use crate::file::{File, Look, Parts};

/// What stands in the text where a picture is: a hard space.
const PLACE: u8 = 0xca;
/// What a file means that says nothing of its looks: that of the system.
const PLAIN: Look = Look { start: 0, height: 16, font: 1, face: 0, size: 0, color: Rgb::BLACK };
const USUAL_SIZE: u16 = 12;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let mut parts = file.parts_within(&mut budget)?;
    let mut losses = Losses::new();
    if parts.is_damaged {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    if parts.has_sound {
        losses.add(What::Object, How::Dropped, Place::Document);
    }
    let pictures = std::mem::take(&mut parts.pictures);
    let mut reader = Reader {
        document: Document::default(),
        losses,
        budget,
        is_japanese: false,
        look: PLAIN,
        chars: CharProps::default(),
        inlines: Vec::new(),
        blocks: Vec::new(),
        empty: 0,
    };
    reader.document(&parts, pictures)?;
    Ok((reader.document, reader.losses))
}

struct Reader {
    document: Document,
    losses: Losses,
    budget: Budget,
    /// The text that is in no font of its own is that of a Japanese Macintosh.
    is_japanese: bool,
    /// The look that holds, and what it says beyond the usual one.
    look: Look,
    chars: CharProps,
    /// The line that is not whole yet, and the ones before it.
    inlines: Vec<Inline>,
    blocks: Vec<Block>,
    /// So many of the next lines are the room for a picture, if there is nothing in them.
    empty: usize,
}

/// The font by its number: its name, and whether that is surely the right one. Those that programs brought have numbers that were
/// others on each Macintosh.
fn font(number: u16) -> (&'static str, bool) {
    if let Some(name) = mac_font::name(number) {
        return (name, true);
    }
    // The first font of a script is that of the system there. SimpleText itself shows Geneva if it does not have a font.
    let system = match number & !0x1ff {
        0x4000 => "Osaka",
        0x4200 => "Taipei",
        0x4400 => "Seoul",
        0x7000 => "Beijing",
        _ => return ("Geneva", false),
    };
    (system, is_of_system(number))
}

/// Whether a font is one that menus are in: Chicago, or the first font of another script.
fn is_of_system(font: u16) -> bool {
    font == mac_font::CHICAGO || font >= 0x4000 && font & 0x1ff == 0
}

/// Whether text is that of a Japanese Macintosh. Its bytes above ASCII make pairs of Shift JIS, but for a few in damaged text, and many
/// of these are kana and signs, which begin with bytes that are rare letters elsewhere.
fn is_japanese<'t>(pieces: impl Iterator<Item = &'t [u8]>) -> bool {
    const LEAST: usize = 4;
    let (mut pairs, mut kana, mut wrong) = (0, 0, 0);
    for piece in pieces {
        let mut bytes = piece.iter();
        while let Some(&byte) = bytes.next() {
            if !matches!(byte, 0x81..=0x9f | 0xe0..=0xfc) {
                continue;
            }
            match bytes.next() {
                Some(0x40..=0x7e | 0x80..=0xfc) => pairs += 1,
                _ => wrong += 1,
            }
            kana += usize::from(byte <= 0x83);
        }
    }
    pairs >= LEAST && 6 * kana > pairs && 20 * wrong < pairs
}

fn size(look: &Look) -> u16 {
    if look.size == 0 { USUAL_SIZE } else { look.size }
}

impl Reader {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.blocks.len() as u64));
    }

    /// The number of the font that one stands for.
    fn font(&self, number: u16) -> u16 {
        if self.is_japanese && number < 2 { 0x4000 } else { number }
    }

    fn document(&mut self, parts: &Parts, pictures: Vec<Vec<u8>>) -> Result<(), Error> {
        let Parts { text, looks, .. } = parts;
        self.budget.work(text.len() + 2 * looks.len())?;
        // The place where each look ends.
        let end = |at: usize| looks.get(at + 1).map_or(text.len(), |next| next.start).min(text.len());
        let first = looks.first().map_or(text.len(), |look| look.start).min(text.len());
        let of = |(at, look): (usize, &Look)| text.get(look.start..end(at)).unwrap_or_default();
        // The fonts 0 and 1 are other ones on a Macintosh for another script.
        let usual = looks.iter().enumerate().filter(|(_, look)| look.font < 2).map(of);
        self.is_japanese = is_japanese(std::iter::once(&text[..first]).chain(usual));
        let mut counts: HashMap<(u16, u16), usize> = HashMap::new();
        for (at, look) in looks.iter().enumerate() {
            *counts.entry((self.font(look.font), size(look))).or_default() += of((at, look)).len();
        }
        if looks.is_empty() {
            counts.insert((self.font(PLAIN.font), USUAL_SIZE), 0);
        }
        let most = counts.into_iter().max_by_key(|&(look, count)| (count, std::cmp::Reverse(look)));
        let (usual, points) = most.map_or((PLAIN.font, USUAL_SIZE), |(look, _)| look);
        self.document.default_chars = CharProps {
            font: Some(font(usual).0.into()),
            size: Some(Length::points(points.into())),
            ..CharProps::default()
        };

        let mut pictures = pictures.into_iter();
        self.set(PLAIN);
        self.stretch(&text[..first], &mut pictures)?;
        for (at, look) in looks.iter().enumerate() {
            let stretch = of((at, look));
            if !stretch.is_empty() {
                self.set(*look);
                self.stretch(stretch, &mut pictures)?;
            }
        }
        // The text ends with the end of a line, or without it.
        if !self.inlines.is_empty() || self.blocks.is_empty() {
            self.end_line()?;
        }
        let blocks = std::mem::take(&mut self.blocks);
        self.document.sections.push(Section { blocks, ..Section::default() });
        Ok(())
    }

    /// The look that the text has from here on.
    fn set(&mut self, look: Look) {
        let look = Look { font: self.font(look.font), ..look };
        let on = |bit: u8| (look.face & bit != 0).then_some(true);
        let (name, is_right) = font(look.font);
        if !is_right {
            self.lose(What::Font, How::Replaced);
        }
        let usual = &self.document.default_chars;
        let points = Length::points(size(&look).into());
        self.chars = CharProps {
            font: (usual.font.as_deref() != Some(name)).then(|| Arc::from(name)),
            size: (usual.size != Some(points)).then_some(points),
            bold: on(1),
            italic: on(2),
            underline: on(4).map(|_| Underline::Single),
            outline: on(8),
            shadow: on(16),
            // QuickDraw moves letters by a point.
            spacing: match look.face & 0x60 {
                0x20 => Some(Length::points(-1)),
                0x40 => Some(Length::points(1)),
                _ => None,
            },
            color: (look.color != Rgb::BLACK).then_some(Color::Rgb(look.color)),
            ..CharProps::default()
        };
        self.look = look;
    }

    /// Text that has one look.
    fn stretch(
        &mut self,
        mut text: &[u8],
        pictures: &mut impl ExactSizeIterator<Item = Vec<u8>>,
    ) -> Result<(), Error> {
        let page = mac_font::page(self.look.font);
        let is_roman = page.is_none_or(|page| page == charset::MAC_ROMAN);
        while let Some(&byte) = text.first() {
            let is_letter =
                |&byte: &u8| !byte.is_ascii_control() && !(byte == PLACE && is_roman && pictures.len() > 0);
            let len = text.iter().position(|byte| !is_letter(byte)).unwrap_or(text.len());
            if len > 0 {
                self.letters(&text[..len], page)?;
                text = &text[len..];
                continue;
            }
            text = &text[1..];
            let sign = usize::from(byte).checked_sub(0x11).and_then(|at| mac_font::CHICAGO_SIGNS.get(at));
            match byte {
                b'\r' => {
                    // Text of another computer.
                    text = text.strip_prefix(b"\n").unwrap_or(text);
                    self.end_line()?;
                }
                b'\n' => self.end_line()?,
                b'\t' => self.put(InlineKind::Tab)?,
                PLACE => {
                    let picture = pictures.next().unwrap_or_default();
                    self.picture(picture)?;
                }
                _ => match sign.filter(|_| is_of_system(self.look.font)) {
                    Some(sign) => self.text(sign.to_string())?,
                    None => self.lose(What::Character, How::Dropped),
                },
            }
        }
        Ok(())
    }

    fn letters(&mut self, bytes: &[u8], page: Option<u16>) -> Result<(), Error> {
        let has_signs = mac_font::has_signs(self.look.font);
        let sign = |&byte: &u8| match byte {
            b' ' => ' ',
            _ => char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN),
        };
        let text = match page {
            _ if has_signs => bytes.iter().map(sign).collect(),
            Some(charset::MAC_ROMAN) => charset::mac_roman_text(bytes),
            Some(page) => charset::mac_text(page, bytes).into_owned(),
            // Only the letters of ASCII are known of these.
            None => {
                bytes.iter().map(|&byte| if byte < 0x80 { byte.into() } else { charset::UNKNOWN }).collect()
            }
        };
        if text.contains(charset::UNKNOWN) {
            self.lose(What::Character, How::Replaced);
        }
        self.text(text)
    }

    fn text(&mut self, text: String) -> Result<(), Error> {
        self.budget.memory(text.len())?;
        if let Some(Inline { props, kind: InlineKind::Text(last), .. }) = self.inlines.last_mut()
            && *props == self.chars
        {
            last.push_str(&text);
            return Ok(());
        }
        self.put(InlineKind::Text(text))
    }

    fn put(&mut self, kind: InlineKind) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        self.inlines.push(Inline { props: self.chars.clone(), ..Inline::new(kind) });
        Ok(())
    }

    fn end_line(&mut self) -> Result<(), Error> {
        let mut inlines = std::mem::take(&mut self.inlines);
        let is_blank = |inline: &Inline| match &inline.kind {
            InlineKind::Text(text) => text.chars().all(char::is_whitespace),
            InlineKind::Tab => true,
            _ => false,
        };
        let is_picture = |inline: &Inline| matches!(inline.kind, InlineKind::Picture(_));
        let mut props = ParaProps::default();
        if inlines.iter().any(is_picture) {
            // Pictures are in the middle of the page, over the text of their line if there is some.
            let (pictures, rest): (Vec<Inline>, Vec<Inline>) = inlines.into_iter().partition(is_picture);
            if !rest.iter().all(is_blank) {
                self.push(rest, ParaProps::default())?;
            }
            inlines = pictures;
            props.alignment = Some(Alignment::Center);
        } else if self.empty > 0 {
            self.empty -= 1;
            if inlines.iter().all(is_blank) {
                return Ok(());
            }
            self.empty = 0;
        }
        self.push(inlines, props)
    }

    fn push(&mut self, inlines: Vec<Inline>, props: ParaProps) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>())?;
        let mark = self.chars.clone();
        self.blocks.push(Block::Paragraph(Paragraph { props, inlines, mark, ..Paragraph::default() }));
        Ok(())
    }

    /// A picture, with the empty lines below it that make room for it.
    fn picture(&mut self, data: Vec<u8>) -> Result<(), Error> {
        let side = |i: usize| data.get(2 + 2 * i..).and_then(<[u8]>::first_chunk).copied();
        let edges = [0, 1, 2, 3].map(|i| side(i).map_or(0, |side| i32::from(i16::from_be_bytes(side))));
        let [height, width] = [edges[2] - edges[0], edges[3] - edges[1]];
        if width <= 0 || height <= 0 {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        }
        // A height that is none stands for that of the font.
        let line = if self.look.height > 0 { self.look.height } else { PLAIN.height }.unsigned_abs();
        // It starts where its own line does.
        self.empty = self.empty.max((height.unsigned_abs().div_ceil(line.into()) - 1) as usize);
        self.budget.memory(size_of::<Picture>())?;
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: PictureKind::Pict, data: data.into() });
        let [width, height] = [width, height].map(|side| Some(Length::points(side.into())));
        self.put(InlineKind::Picture(PlacedPicture { width, height, ..PlacedPicture::new(id) }))
    }
}
