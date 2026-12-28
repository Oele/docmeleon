//! From a file of Write to a document.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, How, Length, Limits, Losses, Place as Where, Unit, What};
use docmeleon_packing::{charset, windows_font};
use docmeleon_text::{
    Alignment as Along, Bands, Block, CharProps, Document, Field, FieldKind, Font, FontFamily, Inline,
    InlineKind, LineSpacing, Lines, Page, ParaProps, Paragraph, Picture, PictureId, PictureKind,
    PlacedPicture, Position, Section, Sides, TabKind, TabStop, Underline,
};

use crate::file::{Alignment, Band, File, Look, Paper, Parts, Ruler};
use crate::{byte, object};

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let parts = file.parts(limits)?;
    let mut losses = Losses::new();
    for _ in 0..parts.damaged {
        losses.add(What::Damage, How::Dropped, Where::Document);
    }
    let page = if parts.paper.is_sound() {
        page(&parts.paper)
    } else {
        losses.add(What::Section, How::Replaced, Where::Document);
        page(&Paper { first_page: parts.paper.first_page, ..Paper::default() })
    };
    let mut reader = Reader {
        parts: &parts,
        fonts: Vec::new(),
        page,
        plain: Look::default(),
        last: None,
        look: 0,
        document: Document::default(),
        losses,
        budget: Budget::new(limits),
        paragraph: 0,
    };
    reader.document()?;
    Ok((reader.document, reader.losses))
}

/// A font as text needs it.
struct Letters {
    name: Arc<str>,
    has_signs: bool,
    /// The number of its character set.
    set: u16,
}

struct Reader<'a> {
    parts: &'a Parts<'a>,
    fonts: Vec<Letters>,
    page: Page,
    /// The size and the font that most of the text has.
    plain: Look,
    /// The look of the last letter, and what it says beyond that.
    last: Option<(Look, CharProps)>,
    /// Which of the looks holds where the reader is.
    look: usize,
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
}

/// A paragraph, and where it belongs.
struct Placed {
    band: Option<Band>,
    paragraph: Paragraph,
}

fn page(paper: &Paper) -> Page {
    let twips = |n: u16| Length::twips(n.into());
    let rest = |all: u16, taken: [u16; 2]| twips(all) - twips(taken[0]) - twips(taken[1]);
    Page {
        width: twips(paper.width),
        height: twips(paper.height),
        margins: Sides {
            top: twips(paper.top),
            right: rest(paper.width, [paper.left, paper.text_width]),
            bottom: rest(paper.height, [paper.top, paper.text_height]),
            left: twips(paper.left),
        },
        gutter: Length::ZERO,
        header: twips(paper.header),
        footer: twips(paper.height) - twips(paper.footer),
    }
}

impl<'a> Reader<'a> {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Where::Paragraph(self.paragraph));
    }

    fn document(&mut self) -> Result<(), Error> {
        for font in &self.parts.fonts {
            let (name, set) = windows_font::name(&font.name);
            let name = name.trim_matches(|c: char| c.is_control() || c.is_whitespace());
            let mut known = Font::by_name(name);
            let family = FontFamily::from_windows(font.family >> 4);
            if family != FontFamily::Unknown && family != known.family && !name.is_empty() {
                (known.family, known.is_fixed) = (family, None);
                self.document.fonts.push(known);
            }
            self.fonts.push(Letters {
                has_signs: windows_font::has_signs(name),
                set: set.unwrap_or(charset::WINDOWS_WEST),
                name: name.into(),
            });
        }
        self.plain();
        self.document.default_chars = CharProps {
            font: self.fonts.get(usize::from(self.plain.font)).map(|font| font.name.clone()),
            size: Some(Length::new(self.plain.size.into(), Unit::HALF_POINT)),
            ..CharProps::default()
        };
        self.document.default_tab = Some(Length::twips(720));
        let mut section = Section { page: self.page, ..Section::default() };
        section.first_page = self.parts.paper.first_page.map(u32::from);

        let mut bands: [Vec<Placed>; 2] = Default::default();
        for placed in self.paragraphs()? {
            match placed.band {
                // They come before the text. Some programs put those of a next section among it, which Write does not know.
                Some(_) if !section.blocks.is_empty() => {
                    if !placed.paragraph.is_empty() {
                        self.losses.add(What::Header, How::Dropped, Where::Document);
                    }
                }
                Some(band) => bands[usize::from(band.is_footer)].push(placed),
                None => section.blocks.push(Block::Paragraph(placed.paragraph)),
            }
        }
        let on_first = |placed: &&Placed| placed.band.is_some_and(|band| band.on_first_page);
        section.first_page_differs = bands.iter().flatten().any(|placed| !on_first(&placed));
        for (all, out) in bands.iter().zip([&mut section.headers, &mut section.footers]) {
            if all.is_empty() {
                continue;
            }
            let blocks = |placed: &Placed| Block::Paragraph(placed.paragraph.clone());
            let first: Vec<Block> = all.iter().filter(on_first).map(blocks).collect();
            *out = Bands {
                first: (section.first_page_differs && !first.is_empty()).then_some(first),
                other: Some(all.iter().map(blocks).collect()),
                even: None,
            };
        }
        self.document.sections.push(section);
        Ok(())
    }

    /// Finds the size and the font that most of the text has. The bytes of pictures are no text.
    fn plain(&mut self) {
        let mut counts: HashMap<(u8, u16), usize> = HashMap::new();
        let mut rulers = self.parts.rulers.iter().peekable();
        let mut from = 0;
        for (end, look) in &self.parts.looks {
            let to = (*end).min(self.parts.text.len());
            let count = counts.entry((look.size, look.font)).or_default();
            while from < to {
                while rulers.next_if(|ruler| ruler.0 <= from).is_some() {}
                let (next, is_text) =
                    rulers.peek().map_or((to, true), |(end, ruler)| (*end, !ruler.is_picture));
                let next = next.min(to);
                *count += if is_text { next - from } else { 0 };
                from = next;
            }
        }
        let most = counts.iter().max_by_key(|&(&key, &count)| (count, std::cmp::Reverse(key)));
        if let Some((&(size, font), _)) = most {
            self.plain = Look { size, font, ..Look::default() };
        }
    }

    fn paragraphs(&mut self) -> Result<Vec<Placed>, Error> {
        let parts = self.parts;
        let text = &parts.text[..];
        let usual = Ruler::default();
        let (mut out, mut at, mut number) = (Vec::<Placed>::new(), 0, 0);
        // Where the next picture starts.
        let (mut picture_number, mut picture) = (0, 0);
        let mut new_page = false;
        let start_of = |number: usize| number.checked_sub(1).map_or(0, |before| parts.rulers[before].0);
        while at < text.len() {
            self.budget.work(1)?;
            while parts.rulers.get(number).is_some_and(|ruler| ruler.0 <= at) {
                number += 1;
            }
            let (end, ruler) =
                parts.rulers.get(number).map_or((text.len(), &usual), |ruler| (ruler.0, &ruler.1));
            let end = end.min(text.len());
            if ruler.is_picture && object::is_picture(&text[at..end]) {
                let inline = self.picture(&text[at..end])?;
                let mut paragraph = self.start(ruler, &mut new_page);
                paragraph.mark = self.chars_at(end - 1);
                if let Some((left, inline)) = inline {
                    // Where it is by its alignment, the file says how far that was from the left before it was scaled.
                    let is_moved = matches!(ruler.alignment, Alignment::Left | Alignment::Justify);
                    let left = if is_moved { left } else { Length::ZERO };
                    let left = left + paragraph.props.left.unwrap_or_default();
                    paragraph.props.left = Some(left).filter(|&left| left != Length::ZERO);
                    paragraph.inlines.push(Inline { props: paragraph.mark.clone(), ..inline });
                }
                self.push(ruler, paragraph, &mut out)?;
                at = end;
                continue;
            }
            if picture <= at {
                picture_number = picture_number.max(number + 1);
                while parts.rulers.get(picture_number).is_some_and(|ruler| !ruler.1.is_picture) {
                    picture_number += 1;
                }
                let is_there = picture_number < parts.rulers.len();
                picture = if is_there { start_of(picture_number).min(text.len()) } else { text.len() };
            }
            let rest = &text[at..picture.max(at + 1)];
            // A line feed ends a paragraph, and the carriage return before it goes with it. One alone ends nothing.
            let end = rest.iter().position(|&b| matches!(b, b'\n' | byte::PAGE_BREAK));
            let is_page = end.is_some_and(|end| rest[end] == byte::PAGE_BREAK);
            let next = end.map_or(rest.len(), |end| end + 1);
            let len = match rest[..next] {
                [.., b'\r', b'\n'] => next - 2,
                _ => end.unwrap_or(next),
            };
            let after = next - len;
            // A page break after a page break leaves a page with nothing on it.
            if len > 0 || !is_page || new_page || out.iter().all(|placed| placed.band.is_some()) {
                let mut paragraph = self.start(ruler, &mut new_page);
                self.letters(at..at + len, &mut paragraph.inlines)?;
                paragraph.mark = self.chars_at(if after > 0 { at + len } else { at + len - 1 });
                self.push(ruler, paragraph, &mut out)?;
            }
            new_page |= is_page;
            at += len + after;
        }
        // The last paragraph is empty if there is one that starts where the text ends.
        let last = parts.rulers.last().filter(|_| start_of(parts.rulers.len().max(1) - 1) >= text.len());
        if last.is_some() || new_page || out.iter().all(|placed| placed.band.is_some()) {
            let ruler = last.map(|last| Ruler { is_picture: false, band: None, ..last.1.clone() });
            let ruler = ruler.unwrap_or_default();
            let mut paragraph = self.start(&ruler, &mut new_page);
            paragraph.mark = self.chars_at(text.len().saturating_sub(1));
            self.push(&ruler, paragraph, &mut out)?;
        }
        Ok(out)
    }

    fn push(&mut self, ruler: &Ruler, paragraph: Paragraph, out: &mut Vec<Placed>) -> Result<(), Error> {
        self.budget.memory(size_of::<Placed>() + paragraph.inlines.len() * size_of::<Inline>())?;
        out.push(Placed { band: ruler.band, paragraph });
        self.paragraph += 1;
        Ok(())
    }

    /// A paragraph with nothing in it.
    fn start(&mut self, ruler: &Ruler, new_page: &mut bool) -> Paragraph {
        let twips = |n: i16| Length::twips(n.into());
        let mut edges = [twips(ruler.left), twips(ruler.right)];
        if ruler.band.is_some() {
            // Those of headers and footers are from the edge of the paper.
            edges = [edges[0] - self.page.margins.left, edges[1] - self.page.margins.right];
        }
        let is_length = |length: &Length| *length != Length::ZERO;
        let stops = ruler.stops.iter().map(|stop| TabStop {
            position: Length::twips(stop.at.into()),
            kind: if stop.is_decimal { TabKind::Decimal } else { TabKind::Left },
            ..TabStop::default()
        });
        let props = ParaProps {
            alignment: match ruler.alignment {
                Alignment::Left => None,
                Alignment::Center => Some(Along::Center),
                Alignment::Right => Some(Along::Right),
                Alignment::Justify => Some(Along::Justify),
            },
            left: Some(edges[0]).filter(is_length),
            right: Some(edges[1]).filter(is_length),
            first_line: Some(twips(ruler.first)).filter(is_length),
            line_spacing: Some(ruler.spacing)
                .filter(|&spacing| spacing > 0 && spacing != 240)
                .map(|spacing| LineSpacing::Multiple(Lines::new(spacing.unsigned_abs().into(), 240))),
            tabs: Some(stops.collect::<Vec<_>>()).filter(|stops| !stops.is_empty()),
            // Headers are on every page anyway.
            page_break_before: (ruler.band.is_none() && std::mem::take(new_page)).then_some(true),
            ..ParaProps::default()
        };
        Paragraph { props, ..Paragraph::default() }
    }

    /// The look at a place, and where the next one starts. Places come in order.
    fn look_at(&mut self, at: usize) -> (Look, usize) {
        let looks = &self.parts.looks;
        while looks.get(self.look).is_some_and(|look| look.0 <= at) {
            self.look += 1;
        }
        looks.get(self.look).map_or((Look::default(), usize::MAX), |&(end, look)| (look, end))
    }

    fn chars_at(&mut self, at: usize) -> CharProps {
        let look = self.look_at(at).0;
        self.chars(look)
    }

    /// What a look says beyond that of most of the text.
    fn chars(&mut self, look: Look) -> CharProps {
        if let Some((_, props)) = self.last.as_ref().filter(|last| last.0 == look) {
            return props.clone();
        }
        let half_points = |n: i64| Length::new(n, Unit::HALF_POINT);
        let font = self.fonts.get(usize::from(look.font)).filter(|_| look.font != self.plain.font);
        let props = CharProps {
            font: font.map(|font| font.name.clone()),
            size: (look.size != self.plain.size).then(|| half_points(look.size.into())),
            bold: look.bold.then_some(true),
            italic: look.italic.then_some(true),
            underline: look.underline.then_some(Underline::Single),
            position: (look.raised != 0).then(|| Position::Raised(half_points(look.raised.into()))),
            ..CharProps::default()
        };
        self.last = Some((look, props.clone()));
        props
    }

    fn letters(&mut self, range: std::ops::Range<usize>, out: &mut Vec<Inline>) -> Result<(), Error> {
        let mut at = range.start;
        while at < range.end {
            let (look, end) = self.look_at(at);
            let end = end.min(range.end);
            let props = self.chars(look);
            let text = &self.parts.text[at..end];
            self.budget.work(text.len())?;
            self.budget.memory(2 * text.len() + size_of::<Inline>())?;
            // Text goes on after a look that says the same, or something that no document has.
            let last = out.pop_if(|last| matches!(last.kind, InlineKind::Text(_)) && last.props == props);
            let mut letters = match last.map(|last| last.kind) {
                Some(InlineKind::Text(letters)) => letters,
                _ => String::new(),
            };
            let is_control = |&b: &u8| b < b' ';
            let mut rest = text;
            while !rest.is_empty() {
                let len = rest.iter().position(is_control).unwrap_or(rest.len());
                self.decode(&rest[..len], look.font, &mut letters);
                let Some(&control) = rest.get(len) else { break };
                rest = &rest[len + 1..];
                let kind = match control {
                    byte::TAB => InlineKind::Tab,
                    // Files that Word made have its line breaks.
                    byte::LINE => InlineKind::LineBreak,
                    byte::PAGE_NUMBER if look.is_page_number => {
                        InlineKind::Field(Field { kind: FieldKind::PageNumber, result: Vec::new() })
                    }
                    byte::SOFT_HYPHEN => {
                        letters.push('\u{ad}');
                        continue;
                    }
                    _ => {
                        self.lose(What::Character, How::Dropped);
                        continue;
                    }
                };
                self.budget.memory(size_of::<Inline>())?;
                if !letters.is_empty() {
                    let kind = InlineKind::Text(std::mem::take(&mut letters));
                    out.push(Inline { props: props.clone(), ..Inline::new(kind) });
                }
                out.push(Inline { props: props.clone(), ..Inline::new(kind) });
            }
            if !letters.is_empty() {
                out.push(Inline { props, ..Inline::new(InlineKind::Text(letters)) });
            }
            at = end;
        }
        Ok(())
    }

    /// Adds text of a font, without control characters.
    fn decode(&mut self, text: &[u8], font: u16, out: &mut String) {
        let font = self.fonts.get(usize::from(font));
        if font.is_some_and(|font| font.has_signs) {
            out.extend(text.iter().map(|&b| match b {
                b' ' => ' ',
                _ => char::from_u32(0xf000 + u32::from(b)).unwrap_or(charset::UNKNOWN),
            }));
            return;
        }
        let set = font.map_or(charset::WINDOWS_WEST, |font| font.set);
        for c in charset::decode(set, text).chars() {
            // Codes that a set leaves empty.
            if c.is_control() || c == charset::UNKNOWN {
                self.lose(What::Character, How::Dropped);
            } else {
                out.push(c);
            }
        }
    }

    fn picture(&mut self, data: &'a [u8]) -> Result<Option<(Length, Inline)>, Error> {
        self.budget.work(data.len() / 16)?;
        let found = object::find(data, &mut self.budget)?;
        let Some(object::Found { left, image, is_object }) = found else {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        if is_object {
            self.lose(What::Object, if image.is_some() { How::Replaced } else { How::Dropped });
        }
        let Some(object::Image { kind, data, size: [width, height] }) = image else {
            if !is_object {
                self.lose(What::Picture, How::Dropped);
            }
            return Ok(None);
        };
        self.budget.memory(data.len())?;
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind, data: Arc::from(&data[..]) });
        debug_assert!(matches!(kind, PictureKind::Dib | PictureKind::Wmf));
        let placed = PlacedPicture { picture: id, width, height, crop: Sides::default(), description: None };
        Ok(Some((left, Inline::new(InlineKind::Picture(placed)))))
    }
}
