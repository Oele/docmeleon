//! From a file of Works to a document.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, What};
use docmeleon_packing::{charset, mac_font as fonts};
use docmeleon_text::{
    Alignment, Block, Break, CharProps, Document, Field, FieldKind, Inline, InlineKind, LineSpacing, Lines,
    Page, ParaProps, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Position, Section, TabStop,
    Underline,
};

use crate::file::{Content, File, Font, Look, Paragraph as Read, Parts, Placed, Right, Ruler, Story, Thing};

/// A picture that is not wider or higher than so many points is a line: version 1 has nothing else to draw one with.
const LINE: i32 = 4;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    let mut losses = Losses::new();
    for _ in 0..parts.damaged {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    let mut reader = Reader {
        page: parts.page,
        plain: Look::default(),
        last: Default::default(),
        document: Document::default(),
        losses,
        budget,
        paragraph: 0,
    };
    reader.document(parts)?;
    Ok((reader.document, reader.losses))
}

struct Reader {
    page: Page,
    /// The font and the size that most of the text has.
    plain: Look,
    /// The look of the last letter, and what it says beyond that.
    last: (Look, CharProps),
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
}

impl Reader {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    fn document(&mut self, parts: Parts) -> Result<(), Error> {
        self.plain = self.most_used(&parts.main)?;
        self.document.default_chars = CharProps {
            font: Some(self.font(&self.plain.font)),
            size: Some(Length::points(self.plain.size.into())),
            ..CharProps::default()
        };
        self.last = (self.plain.clone(), CharProps::default());
        self.document.default_tab = Some(parts.default_tab);
        let mut section = Section { page: self.page, ..Section::default() };
        section.headers.other = parts.header.map(|story| self.story(story)).transpose()?;
        section.footers.other = parts.footer.map(|story| self.story(story)).transpose()?;
        section.blocks = self.story(parts.main)?;
        self.document.sections.push(section);
        Ok(())
    }

    fn most_used(&mut self, story: &Story) -> Result<Look, Error> {
        let mut counts: HashMap<(&Font, u16), usize> = HashMap::new();
        for paragraph in &story.paragraphs {
            self.budget.work(paragraph.pieces.len() + 1)?;
            *counts.entry((&paragraph.end.font, paragraph.end.size)).or_default() += 1;
            for piece in &paragraph.pieces {
                let len = if let Content::Text(text) = &piece.content { text.len() } else { 1 };
                *counts.entry((&piece.look.font, piece.look.size)).or_default() += len;
            }
        }
        let most = counts.into_iter().max_by_key(|((font, size), count)| {
            (*count, std::cmp::Reverse((font.number, font.name.clone(), *size)))
        });
        Ok(most.map_or_else(Look::default, |((font, size), _)| Look {
            font: font.clone(),
            size,
            ..Look::default()
        }))
    }

    /// The name of a font: its own, or that which Apple gave its number, or the one that Works starts with.
    fn font(&self, font: &Font) -> Arc<str> {
        font.name.clone().unwrap_or_else(|| fonts::name(font.number).unwrap_or("Geneva").into())
    }

    fn story(&mut self, story: Story) -> Result<Vec<Block>, Error> {
        let mut out = Vec::new();
        let mut placed = story.placed.into_iter().peekable();
        for (number, paragraph) in story.paragraphs.into_iter().enumerate() {
            self.push(&paragraph, &mut out)?;
            while let Some(thing) = placed.next_if(|placed| placed.beside <= number) {
                self.placed(thing, &mut out)?;
            }
        }
        for thing in placed {
            self.placed(thing, &mut out)?;
        }
        if out.is_empty() {
            self.push(&Read::default(), &mut out)?;
        }
        Ok(out)
    }

    /// Adds a paragraph.
    fn push(&mut self, read: &Read, out: &mut Vec<Block>) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>() + read.ruler.tabs.len() * size_of::<TabStop>())?;
        let mut paragraph = Paragraph { props: self.paras(&read.ruler), ..Paragraph::default() };
        paragraph.props.page_break_before = read.new_page.then_some(true);
        for piece in &read.pieces {
            self.look(&piece.look);
            match &piece.content {
                Content::Text(text) => self.text(text, &mut paragraph)?,
                Content::PageNumber => self.field(FieldKind::PageNumber, &mut paragraph)?,
                Content::Date => self.field(FieldKind::Date, &mut paragraph)?,
                Content::Time => self.field(FieldKind::Time, &mut paragraph)?,
                Content::Merge { field, .. } => {
                    self.lose(What::Field, How::Approximated);
                    self.budget.memory(8 * field.len())?;
                    let name = charset::mac_roman_text(field);
                    let result = vec![Inline {
                        props: self.last.1.clone(),
                        ..Inline::new(InlineKind::Text(format!("«{name}»")))
                    }];
                    // Between quotes nothing may stand that ends them.
                    let name = name.replace(['"', '\\'], " ");
                    let kind = FieldKind::Word(format!("MERGEFIELD \"{name}\""));
                    self.inline(InlineKind::Field(Field { kind, result }), &mut paragraph)?;
                }
                Content::PageBreak => self.inline(InlineKind::Break(Break::Page), &mut paragraph)?,
                Content::Note => self.lose(What::Note, How::Dropped),
                Content::Title | Content::Other(_) => self.lose(What::Field, How::Dropped),
            }
        }
        self.look(&read.end);
        paragraph.mark = self.last.1.clone();
        self.paragraph += 1;
        out.push(Block::Paragraph(paragraph));
        Ok(())
    }

    fn paras(&mut self, ruler: &Ruler) -> ParaProps {
        let points = |n: i16| Length::points(n.into());
        let said = |length: Length| Some(length).filter(|&length| length != Length::ZERO);
        let margins = self.page.margins;
        let right = match ruler.right {
            Right::FromLeft(edge) => self.page.width - margins.left - margins.right - points(edge),
            Right::FromRight(indent) => points(indent),
        };
        // Widths in points do not come out on margins in other units.
        let is_nothing = right > Length::points(-1) && right < Length::points(1);
        let mut tabs: Vec<TabStop> = Vec::new();
        for tab in &ruler.tabs {
            let position = Length::points(tab.at.into());
            if tabs.iter().all(|other| other.position != position) {
                tabs.push(TabStop { position, kind: tab.kind, ..TabStop::default() });
            }
        }
        tabs.sort_by_key(|tab| tab.position);
        ParaProps {
            alignment: Some(ruler.alignment).filter(|&alignment| alignment != Alignment::Left),
            left: said(points(ruler.left)),
            right: said(right).filter(|_| !is_nothing),
            first_line: said(points(ruler.first) - points(ruler.left)),
            line_spacing: matches!(ruler.spacing, 3 | 4)
                .then(|| LineSpacing::Multiple(Lines::new(ruler.spacing.into(), 2))),
            tabs: Some(tabs).filter(|tabs| !tabs.is_empty()),
            ..ParaProps::default()
        }
    }

    /// Makes what comes next look so.
    fn look(&mut self, look: &Look) {
        if self.last.0 == *look {
            return;
        }
        if look.font.name.is_none() && fonts::name(look.font.number).is_none() {
            self.lose(What::Font, How::Replaced);
        }
        let on = |bit: u16| (look.style & bit != 0).then_some(true);
        let props = CharProps {
            font: (look.font != self.plain.font).then(|| self.font(&look.font)),
            size: (look.size != self.plain.size).then(|| Length::points(look.size.into())),
            bold: on(1),
            italic: on(2),
            underline: on(4).map(|_| Underline::Single),
            outline: on(8),
            shadow: on(16),
            position: on(64).map(|_| Position::Sub).or(on(32).map(|_| Position::Super)),
            // QuickDraw moves letters by a point.
            spacing: on(128)
                .map(|_| Length::points(-1))
                .or(on(256).map(|_| Length::points(1)))
                .filter(|_| look.style & 384 != 384),
            color: (look.color != Rgb::BLACK).then_some(Color::Rgb(look.color)),
            ..CharProps::default()
        };
        self.last = (look.clone(), props);
    }

    fn text(&mut self, text: &[u8], to: &mut Paragraph) -> Result<(), Error> {
        self.budget.work(text.len())?;
        // A character has three bytes at most.
        self.budget.memory(3 * text.len())?;
        let number = fonts::number(&self.font(&self.last.0.font)).map_or(fonts::GENEVA, |font| font.0);
        for &byte in text {
            let sign = usize::from(byte).checked_sub(0x11).and_then(|at| fonts::CHICAGO_SIGNS.get(at));
            let c = match sign.filter(|_| number == fonts::CHICAGO) {
                Some(&sign) => sign,
                None if byte == b'\t' => {
                    self.inline(InlineKind::Tab, to)?;
                    continue;
                }
                None if byte.is_ascii_control() => {
                    self.lose(What::Character, How::Dropped);
                    continue;
                }
                // Codes that only the font can show.
                None if byte != b' ' && fonts::has_signs(number) => {
                    char::from_u32(0xf000 + u32::from(byte)).unwrap_or(charset::UNKNOWN)
                }
                None => charset::old_mac_roman(byte),
            };
            if let Some(Inline { props, kind: InlineKind::Text(text), .. }) = to.inlines.last_mut()
                && *props == self.last.1
            {
                text.push(c);
            } else {
                self.inline(InlineKind::Text(c.to_string()), to)?;
            }
        }
        Ok(())
    }

    fn field(&mut self, kind: FieldKind, to: &mut Paragraph) -> Result<(), Error> {
        self.inline(InlineKind::Field(Field { kind, result: Vec::new() }), to)
    }

    /// Adds something with the look of [`Reader::last`].
    fn inline(&mut self, kind: InlineKind, to: &mut Paragraph) -> Result<(), Error> {
        self.budget.memory(size_of::<Inline>())?;
        to.inlines.push(Inline { props: self.last.1.clone(), ..Inline::new(kind) });
        Ok(())
    }

    /// Adds what stands on the page as paragraphs after the one that it is beside.
    fn placed(&mut self, placed: Placed, out: &mut Vec<Block>) -> Result<(), Error> {
        let [width, height] = placed.size;
        match placed.thing {
            Thing::Text(paragraphs) => {
                let has_text = paragraphs.iter().any(|paragraph| !paragraph.pieces.is_empty());
                self.lose(What::Object, if has_text { How::Approximated } else { How::Dropped });
                for paragraph in paragraphs.iter().filter(|_| has_text) {
                    self.push(paragraph, out)?;
                }
            }
            Thing::Picture(data) if width > LINE && height > LINE && data.len() > 10 => {
                self.lose(What::Picture, How::Approximated);
                self.budget.memory(size_of::<Picture>() + size_of::<Inline>() + size_of::<Block>())?;
                let picture = PictureId(self.document.pictures.len() as u32);
                self.document.pictures.push(Picture { kind: PictureKind::Pict, data });
                let [width, height] = [width, height].map(|n| Some(Length::points(n.into())));
                let kind =
                    InlineKind::Picture(PlacedPicture { width, height, ..PlacedPicture::new(picture) });
                let left = Length::points(placed.left.into());
                let is_inside = left > Length::ZERO && left < self.page.width;
                let props = ParaProps { left: is_inside.then_some(left), ..ParaProps::default() };
                // In the paragraph itself if there is nothing in it: that is often the room that was made for the picture.
                match out.last_mut() {
                    Some(Block::Paragraph(room)) if room.inlines.is_empty() => {
                        let new_page = room.props.page_break_before;
                        room.props = ParaProps { page_break_before: new_page, ..props };
                        room.inlines.push(Inline::new(kind));
                    }
                    _ => {
                        self.paragraph += 1;
                        let inlines = vec![Inline::new(kind)];
                        out.push(Block::Paragraph(Paragraph { props, inlines, ..Paragraph::default() }));
                    }
                }
            }
            Thing::Picture(_) | Thing::Shape(_) => self.lose(What::Object, How::Dropped),
        }
        Ok(())
    }
}
