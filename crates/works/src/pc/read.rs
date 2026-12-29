//! From a file to a document.

use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, Rgb, Unit, What};
use docmeleon_packing::{charset, windows_font};
use docmeleon_text::{
    Alignment, Bands, Block, Border, BorderKind, Borders, Break, CharProps, Document, Field, FieldKind, Font,
    FontFamily, Inline, InlineKind, Item, Label, LabelPart, Level, LineSpacing, Lines, List, ListId, Note,
    NoteId, NoteKind, NumberKind, Page, ParaProps, Paragraph, Picture, PictureId, PlacedPicture, Position,
    Section, Sides, Strike, TabKind, TabLeader, TabStop, Underline,
};

use super::file::{Band, Content, File, Object, Paragraph as Read, Parts, Version};
use super::looks::{Look, Stand, Tab};

/// The font of the programs for DOS, whose files have only the number that a printer gave a font.
const DOS_FONT: &str = "Courier";
/// The size of letters that say none.
const SIZE: Length = Length::points(12);
/// A line that is one high.
const LINE: i16 = 240;

/// Reads the document in a file, and says what of it the document does not have.
pub fn read(file: &File<'_>, limits: &Limits) -> Result<(Document, Losses), Error> {
    let mut budget = Budget::new(limits);
    let parts = file.parts_within(&mut budget)?;
    let mut losses = Losses::new();
    for _ in 0..parts.damaged {
        losses.add(What::Damage, How::Dropped, Place::Document);
    }
    for _ in 0..parts.bookmarks {
        losses.add(What::Bookmark, How::Dropped, Place::Document);
    }
    let mut reader = Reader {
        version: file.version(),
        page: parts.page,
        fonts: Vec::new(),
        plain: 0,
        set: 0,
        last: Default::default(),
        objects: Vec::new(),
        document: Document::default(),
        losses,
        budget,
        paragraph: 0,
    };
    reader.document(parts)?;
    Ok((reader.document, reader.losses))
}

/// A font as text needs it.
struct Letters {
    code: u8,
    name: Arc<str>,
    has_signs: bool,
    set: Option<u16>,
}

struct Reader {
    version: Version,
    page: Page,
    fonts: Vec<Letters>,
    /// The code of the font of letters that say none.
    plain: u8,
    /// The character set of the text.
    set: u16,
    /// The look of the last letter, and what it says beyond the usual.
    last: (Look, CharProps),
    /// The pictures and objects that were not come by yet.
    objects: Vec<Option<Object>>,
    document: Document,
    losses: Losses,
    budget: Budget,
    paragraph: u64,
}

/// The character set of a text. Files do not say it: those for DOS and of the first Works for Windows have that of a DOS of the
/// West. Where most letters are Russian ones of DOS, the text is Russian.
fn set_of(version: Version, parts: &Parts) -> u16 {
    let (mut latin, mut russian) = (0, 0);
    for piece in parts.main.iter().flat_map(|paragraph| &paragraph.pieces) {
        if let Content::Text(text) = &piece.content {
            latin += text.iter().filter(|b| b.is_ascii_alphabetic()).count();
            russian += text.iter().filter(|b| matches!(b, 0x80..=0xaf | 0xe0..=0xef)).count();
        }
    }
    match version {
        Version::Windows3 | Version::Windows4 => charset::WINDOWS_WEST,
        _ if russian > latin => 866,
        Version::Windows2 => 850,
        _ => 437,
    }
}

impl Reader {
    fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Paragraph(self.paragraph));
    }

    fn document(&mut self, parts: Parts) -> Result<(), Error> {
        self.set = set_of(self.version, &parts);
        self.budget.work(parts.main.len())?;
        for font in &parts.fonts {
            let (name, set) = windows_font::name(&font.name);
            let name = name.trim_matches(|c: char| c.is_control() || c.is_whitespace());
            let mut known = Font::by_name(name);
            let family = FontFamily::from_windows(font.family >> 4);
            if family != FontFamily::Unknown && family != known.family && !name.is_empty() {
                (known.family, known.is_fixed) = (family, None);
                self.document.fonts.push(known);
            }
            let has_signs = windows_font::has_signs(name);
            self.fonts.push(Letters { code: font.code, name: name.into(), has_signs, set });
        }
        let plain = self.letters(self.plain).map_or(DOS_FONT.into(), |font| font.name.clone());
        self.document.default_chars =
            CharProps { font: Some(plain), size: Some(SIZE), ..CharProps::default() };
        self.document.default_tab = Some(parts.default_tab).filter(|&tab| tab > Length::ZERO);

        self.objects = parts.objects.into_iter().map(Some).collect();
        self.budget.memory(parts.notes.len() * size_of::<Note>())?;
        // All of them first: the mark of one can stand in another.
        let none = || Note { kind: NoteKind::Footnote, mark: None, blocks: Vec::new() };
        self.document.notes.extend(parts.notes.iter().map(|_| none()));
        for (number, note) in parts.notes.iter().enumerate() {
            let mut blocks = Vec::new();
            for paragraph in note {
                self.push(paragraph, &mut blocks)?;
            }
            self.document.notes[number].blocks = blocks;
        }
        self.paragraph = 0;
        let mut section = Section { page: self.page, ..Section::default() };
        section.first_page = Some(parts.first_page.into()).filter(|&page| page != 1);
        let (header, footer) = (self.band(parts.header)?, self.band(parts.footer)?);
        let differs = parts.no_first_header && header.is_some() || parts.no_first_footer && footer.is_some();
        section.first_page_differs = differs;
        // A picture in them is the same one twice.
        let bands = |all: Option<Vec<Block>>, none_first: bool| Bands {
            first: all.clone().filter(|_| differs && !none_first),
            other: all,
            even: None,
        };
        section.headers = bands(header, parts.no_first_header);
        section.footers = bands(footer, parts.no_first_footer);
        for paragraph in &parts.main {
            self.push(paragraph, &mut section.blocks)?;
        }
        if section.blocks.is_empty() {
            section.blocks.push(Block::Paragraph(Paragraph::default()));
        }
        self.document.sections.push(section);
        Ok(())
    }

    fn letters(&self, code: u8) -> Option<&Letters> {
        self.fonts.iter().find(|font| font.code == code)
    }

    fn band(&mut self, band: Band) -> Result<Option<Vec<Block>>, Error> {
        let mut blocks = Vec::new();
        match band {
            Band::Line(line) => {
                let paragraph = self.line(&line)?;
                blocks.push(Block::Paragraph(paragraph));
            }
            // One that has nothing in it is there in most files.
            Band::Paragraphs(paragraphs) if paragraphs.iter().any(|one| !one.pieces.is_empty()) => {
                for paragraph in &paragraphs {
                    self.push(paragraph, &mut blocks)?;
                }
            }
            _ => {}
        }
        // The first page may have it again.
        self.budget.memory(blocks.len() * size_of::<Block>())?;
        Ok(Some(blocks).filter(|blocks| !blocks.is_empty()))
    }

    /// A header or a footer of one line: `&l`, `&c` and `&r` say where what follows stands, and others what Works fills in.
    fn line(&mut self, line: &[u8]) -> Result<Paragraph, Error> {
        self.look(&Look::default());
        let mut parts: [Paragraph; 3] = Default::default();
        let mut part = 1;
        let mut rest = line;
        while let Some(at) = rest.iter().position(|&b| b == b'&') {
            self.text(&rest[..at], &mut parts[part])?;
            let code = rest.get(at + 1).copied().unwrap_or(b'&');
            rest = rest.get(at + 2..).unwrap_or_default();
            match code.to_ascii_lowercase() {
                b'l' => part = 0,
                b'c' => part = 1,
                b'r' => part = 2,
                b'p' => self.field(FieldKind::PageNumber, &mut parts[part])?,
                b'd' | b'n' => self.field(FieldKind::Date, &mut parts[part])?,
                b't' => self.field(FieldKind::Time, &mut parts[part])?,
                b'f' => self.field(FieldKind::Word("FILENAME".to_owned()), &mut parts[part])?,
                b'&' => self.text(b"&", &mut parts[part])?,
                _ => self.text(&[b'&', code], &mut parts[part])?,
            }
        }
        self.text(rest, &mut parts[part])?;
        let used = [0, 1, 2].map(|part| !parts[part].inlines.is_empty());
        let mut out = Paragraph::default();
        if let [_, false, false] | [false, _, false] | [false, false, _] = used {
            let at = used.iter().position(|&used| used).unwrap_or(0);
            out.inlines = std::mem::take(&mut parts[at].inlines);
            out.props.alignment = [None, Some(Alignment::Center), Some(Alignment::Right)][at];
            return Ok(out);
        }
        let margins = self.page.margins;
        let width = self.page.width - margins.left - margins.right;
        let stop = |position, kind| TabStop { position, kind, ..TabStop::default() };
        let tabs = vec![stop(width.scaled(1, 2), TabKind::Center), stop(width, TabKind::Right)];
        out.props.tabs = Some(tabs);
        for (at, part) in parts.into_iter().enumerate() {
            if at > 0 {
                self.inline(InlineKind::Tab, &mut out)?;
            }
            out.inlines.extend(part.inlines);
        }
        Ok(out)
    }

    /// Adds a paragraph.
    fn push(&mut self, read: &Read, out: &mut Vec<Block>) -> Result<(), Error> {
        self.budget.memory(size_of::<Block>() + read.stand.tabs.len() * size_of::<TabStop>())?;
        let mut paragraph = Paragraph { props: self.paras(&read.stand), ..Paragraph::default() };
        for (number, piece) in read.pieces.iter().enumerate() {
            self.look(&piece.look);
            match &piece.content {
                Content::Text(text) => {
                    // Before anything else it is the paragraph that starts on a new page.
                    let rest = text.strip_prefix(b"\x0c").filter(|_| number == 0);
                    if rest.is_some() {
                        paragraph.props.page_break_before = Some(true);
                    }
                    self.text(rest.unwrap_or(text), &mut paragraph)?;
                }
                Content::Note(note, mark) => {
                    if let Some(mark) = mark {
                        let mark: Arc<str> = charset::decode(self.set, mark).into();
                        self.document.notes[*note].mark = Some(mark);
                    }
                    self.inline(InlineKind::Note(NoteId(*note as u32)), &mut paragraph)?;
                }
                Content::Object(object) => self.object(*object, &mut paragraph)?,
                Content::Special(2) => self.field(FieldKind::PageNumber, &mut paragraph)?,
                Content::Special(3) => self.field(FieldKind::Date, &mut paragraph)?,
                Content::Special(4) => self.field(FieldKind::Time, &mut paragraph)?,
                Content::Special(5) => self.field(FieldKind::Word("FILENAME".to_owned()), &mut paragraph)?,
                Content::Special(6) => self.inline(InlineKind::NoteNumber, &mut paragraph)?,
                Content::Special(code) => {
                    self.lose(if *code < 0x10 { What::Object } else { What::Character }, How::Dropped)
                }
            }
        }
        self.look(&read.end);
        paragraph.mark = self.last.1.clone();
        if read.stand.bullet {
            paragraph.label = Some(self.bullet(&paragraph.mark));
        }
        self.paragraph += 1;
        out.push(Block::Paragraph(paragraph));
        Ok(())
    }

    fn bullet(&mut self, mark: &CharProps) -> Label {
        if self.document.lists.is_empty() {
            let level = Level {
                kind: NumberKind::None,
                label: vec![LabelPart::Text("•".to_owned())],
                ..Level::default()
            };
            self.document.lists.push(List { levels: vec![level], own: Vec::new() });
        }
        let props = self.document.lists[0].levels[0].label_props(mark);
        let sign = Inline { props: props.clone(), ..Inline::text("•") };
        let inlines = vec![sign, Inline { props, ..Inline::new(InlineKind::Tab) }];
        Label { inlines, item: Some(Item { list: ListId(0), level: 0, start: None }) }
    }

    fn paras(&mut self, stand: &Stand) -> ParaProps {
        let said = |twips: i32| (twips != 0).then(|| Length::twips(twips.into()));
        let mut tabs: Vec<TabStop> = Vec::new();
        for tab in &stand.tabs {
            let stop = tab_stop(*tab);
            if tabs.iter().all(|other| other.position != stop.position) {
                tabs.push(stop);
            }
        }
        tabs.sort_by_key(|tab| tab.position);
        if !stand.is_whole {
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        if stand.shade[2] != 0 {
            // Which colours the pattern makes is not known.
            self.lose(What::ParagraphFormat, How::Dropped);
        }
        ParaProps {
            alignment: match stand.alignment {
                1 => Some(Alignment::Center),
                2 => Some(Alignment::Right),
                3 => Some(Alignment::Justify),
                _ => None,
            },
            left: said(stand.left.into()),
            right: said(stand.right.into()),
            first_line: said(stand.first.into()),
            above: said(stand.above.into()),
            below: said(stand.below.into()),
            line_spacing: (stand.spacing > LINE)
                .then(|| LineSpacing::Multiple(Lines::new(stand.spacing.unsigned_abs().into(), 240))),
            tabs: Some(tabs).filter(|tabs| !tabs.is_empty()),
            keep_together: stand.keep_together.then_some(true),
            keep_with_next: stand.keep_with_next.then_some(true),
            borders: stand.sides.contains(&true).then(|| self.borders(stand)),
            ..ParaProps::default()
        }
    }

    fn borders(&mut self, stand: &Stand) -> Borders {
        let (kind, eighths) = match stand.border & 15 {
            0 => (BorderKind::Single, 8),
            1 => (BorderKind::Single, 16),
            2 => (BorderKind::Double, 6),
            3 => (BorderKind::Dotted, 8),
            5 => (BorderKind::Dashed, 8),
            6 => (BorderKind::Single, 24),
            7 => (BorderKind::Single, 32),
            8 => (BorderKind::Single, 40),
            9 => (BorderKind::Double, 12),
            10 => (BorderKind::Double, 18),
            _ => {
                self.lose(What::ParagraphFormat, How::Approximated);
                (BorderKind::Single, 8)
            }
        };
        let color = match self.version {
            Version::Windows3 | Version::Windows4 => stand.border_color,
            _ => stand.border >> 4,
        };
        let border =
            Border { kind, width: Length::new(eighths, Unit::per_inch(576)), color: self.color(color) };
        let [top, bottom, left, right] = stand.sides.map(|there| there.then_some(border));
        Borders { sides: Sides { top, right, bottom, left }, ..Borders::default() }
    }

    fn color(&self, number: u8) -> Color {
        let of = |colors: &[u32]| {
            let rgb = usize::from(number).checked_sub(1).and_then(|at| colors.get(at));
            rgb.map_or(Color::Auto, |&n| {
                Color::Rgb(Rgb::from_bytes([(n >> 16) as u8, (n >> 8) as u8, n as u8]))
            })
        };
        match self.version {
            Version::Windows3 | Version::Windows4 => of(&[
                0, 0xff, 0xffff, 0xff00, 0xff_00ff, 0xff_0000, 0xff_ff00, 0x80_8080, 0xff_ffff, 0x80, 0x8080,
                0x8000, 0x80_0080, 0x80_0000, 0xc0_c0c0,
            ]),
            _ => of(&[0xff_0000, 0xff00, 0xff, 0xffff, 0xff_00ff, 0xff_ff00]),
        }
    }

    /// Makes what comes next look so.
    fn look(&mut self, look: &Look) {
        if self.last.0 == *look {
            return;
        }
        let font = (look.font != self.plain).then(|| self.letters(look.font).map(|font| font.name.clone()));
        if font == Some(None) {
            self.lose(What::Font, How::Replaced);
        }
        let color = self.color(look.color);
        let on = |bit: u8| (look.style & bit != 0).then_some(true);
        let props = CharProps {
            font: font.flatten(),
            size: (!matches!(look.size, 0 | 24)).then(|| Length::new(look.size.into(), Unit::HALF_POINT)),
            bold: on(1),
            italic: on(2),
            strike: on(4).map(|_| Strike::Single),
            underline: look.underline.then_some(Underline::Single),
            position: match look.raised {
                0 => None,
                1.. => Some(Position::Super),
                _ => Some(Position::Sub),
            },
            color: (color != Color::Auto).then_some(color),
            ..CharProps::default()
        };
        self.last = (*look, props);
    }

    fn text(&mut self, text: &[u8], to: &mut Paragraph) -> Result<(), Error> {
        self.budget.work(text.len())?;
        // A character has three bytes at most.
        self.budget.memory(3 * text.len())?;
        let font = self.letters(self.last.0.font);
        let has_signs = font.is_some_and(|font| font.has_signs);
        let set = font.and_then(|font| font.set).unwrap_or(self.set);
        let mut rest = text;
        while let Some(&first) = rest.first() {
            if first < b' ' {
                rest = &rest[1..];
                let kind = match first {
                    b'\t' => InlineKind::Tab,
                    0x0a | 0x0b | 0x0d => InlineKind::LineBreak,
                    0x0c => InlineKind::Break(Break::Page),
                    0x11 => InlineKind::Text("\u{2011}".to_owned()),
                    0x12 => InlineKind::Text("\u{a0}".to_owned()),
                    0x1f => InlineKind::Text("\u{ad}".to_owned()),
                    _ => {
                        // What was not used of the text is 0 in some files, and those of DOS end with 0x1a.
                        if !matches!(first, 0 | 0x1a) {
                            self.lose(What::Character, How::Dropped);
                        }
                        continue;
                    }
                };
                match kind {
                    InlineKind::Text(letters) => self.letters_in(&letters, to)?,
                    kind => self.inline(kind, to)?,
                }
                continue;
            }
            let len = rest.iter().position(|&b| b < b' ').unwrap_or(rest.len());
            let (letters, after) = rest.split_at(len);
            rest = after;
            if has_signs {
                // Codes that only the font can show.
                let sign = |&b: &u8| {
                    if b == b' ' { ' ' } else { char::from_u32(0xf000 + u32::from(b)).unwrap_or(' ') }
                };
                let letters: String = letters.iter().map(sign).collect();
                self.letters_in(&letters, to)?;
                continue;
            }
            let decoded = charset::decode(set, letters);
            let is_none = |c: char| c.is_control() || c == charset::UNKNOWN;
            if decoded.contains(is_none) {
                self.lose(What::Character, How::Dropped);
                self.letters_in(&decoded.replace(is_none, ""), to)?;
            } else {
                self.letters_in(&decoded, to)?;
            }
        }
        Ok(())
    }

    fn letters_in(&mut self, letters: &str, to: &mut Paragraph) -> Result<(), Error> {
        if let Some(Inline { props, kind: InlineKind::Text(text), .. }) = to.inlines.last_mut()
            && *props == self.last.1
        {
            text.push_str(letters);
            return Ok(());
        }
        if letters.is_empty() { Ok(()) } else { self.inline(InlineKind::Text(letters.to_owned()), to) }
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

    fn object(&mut self, number: usize, to: &mut Paragraph) -> Result<(), Error> {
        let Some(object) = self.objects.get_mut(number).and_then(Option::take) else { return Ok(()) };
        if object.is_object {
            let how = if object.image.is_some() { How::Replaced } else { How::Dropped };
            self.lose(What::Object, how);
        }
        let Some(image) = object.image else {
            if !object.is_object {
                self.lose(What::Picture, How::Dropped);
            }
            return Ok(());
        };
        self.budget.memory(size_of::<Picture>())?;
        let picture = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: image.kind, data: image.data });
        let side = |at: usize| Some(object.size[at]).filter(|&side| side > Length::ZERO).or(image.size[at]);
        let placed = PlacedPicture { width: side(0), height: side(1), ..PlacedPicture::new(picture) };
        self.inline(InlineKind::Picture(placed), to)
    }
}

fn tab_stop(tab: Tab) -> TabStop {
    TabStop {
        position: Length::twips(tab.at.into()),
        kind: [TabKind::Left, TabKind::Center, TabKind::Right, TabKind::Decimal][usize::from(tab.kind & 3)],
        leader: match tab.kind >> 3 {
            1 => TabLeader::Dots,
            2 => TabLeader::Hyphens,
            3 => TabLeader::Line,
            4 => TabLeader::Equals,
            _ => TabLeader::None,
        },
    }
}
