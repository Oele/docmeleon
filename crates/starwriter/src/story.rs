//! Texts: paragraphs after each other, with what stands between and in them.

use std::sync::Arc;

use docmeleon_core::{Error, How, What};
use docmeleon_text::{
    Block, Bookmark, Break, CharProps, Field, FieldKind, Inline, InlineKind, Item, Label, ListId, Note,
    NoteId, NoteKind, Paragraph,
};

use crate::attributes::{Look, NewPage, id};
use crate::bytes::{Bytes, Record, Records};
use crate::fields::{self, Shown};
use crate::file::Version;
use crate::frames::{Anchor, Frame, Stretch, only_picture};
use crate::letters;
use crate::lists::Numbering;
use crate::read::{Flow, Reader, raise};

/// What came of a node of a text.
pub(crate) struct Read {
    /// Paragraphs, tables, and what stands in frames beside them.
    pub(crate) blocks: Vec<Block>,
    /// It starts pages of another style.
    pub(crate) page: Option<NewPage>,
    /// It starts a new page.
    pub(crate) has_break: bool,
}

/// What stands in a text for something else.
const STAND_IN: u8 = 0xff;

/// What a paragraph says of its number.
#[derive(Clone, Copy, Debug, Default)]
struct Numbered {
    level: Option<u8>,
    /// What it showed, if the file has that.
    shown: Option<u16>,
}

/// A mark of a bookmark.
struct Mark {
    at: usize,
    name: Arc<str>,
    is_end: bool,
}

/// What letters look like: the name of a style, and what they and the paragraph say beyond that.
struct Letters {
    style: Option<docmeleon_text::StyleId>,
    props: CharProps,
    has_signs: bool,
}

impl<'a> Reader<'a> {
    /// A text that stands in another one. `data` has the record with its paragraphs.
    pub(crate) fn story(&mut self, data: &'a [u8], flow: &Flow) -> Result<Vec<Block>, Error> {
        self.budget.depth(self.depth)?;
        self.depth += 1;
        let rule = (self.rule.take(), std::mem::take(&mut self.begins_rule));
        let mut blocks = Vec::new();
        let read = (|| {
            for record in Records::new(data).filter(|record| record.kind == b'N') {
                let mut nodes = Records::new(record.split().map_or(&[][..], |split| split.rest.0));
                while let Some(read) = self.next_node(&mut nodes, flow)? {
                    self.budget.memory(read.blocks.len() * size_of::<Block>())?;
                    blocks.extend(read.blocks);
                }
                if nodes.is_broken() {
                    self.damage();
                }
            }
            Ok(())
        })();
        (self.rule, self.begins_rule) = rule;
        self.depth -= 1;
        read.map(|()| blocks)
    }

    /// The same for a text of which the numbers of lists begin anew.
    pub(crate) fn counted_apart(&mut self, data: &'a [u8], flow: &Flow) -> Result<Vec<Block>, Error> {
        let counter = std::mem::take(&mut self.counter);
        let blocks = self.story(data, flow);
        self.counter = counter;
        blocks
    }

    /// The next thing in a text. None after the last.
    pub(crate) fn next_node(&mut self, nodes: &mut Records<'a>, flow: &Flow) -> Result<Option<Read>, Error> {
        let Some(record) = nodes.next() else { return Ok(None) };
        let nothing = Read { blocks: Vec::new(), page: None, has_break: false };
        let read = match record.kind {
            b'T' => self.paragraph(&record, flow)?,
            b'E' => {
                let (table, format) = self.table(&record, flow)?;
                let own: Vec<_> =
                    format.0.into_iter().filter(|own| matches!(own.id, 0x5005 | 0x5006)).collect();
                let mut look = self.look(&own, Some(self.paragraph));
                let has_break = look.paras.page_break_before == Some(true);
                let page = look.page.take();
                if has_break && page.as_ref().is_none_or(|page| page.style.is_none()) {
                    self.lose(What::Table, How::Approximated);
                }
                Read { blocks: table.map(Block::Table).into_iter().collect(), page, has_break }
            }
            b'I' => self.part(&record, flow)?,
            b'G' => Read { blocks: self.picture(&record, flow)?.into_iter().collect(), ..nothing },
            b'O' => Read { blocks: self.object(&record, flow)?.into_iter().collect(), ..nothing },
            // A number by itself, of which it is not known what it says.
            b'i' => nothing,
            _ => {
                self.lose(What::Unknown, How::Dropped);
                nothing
            }
        };
        Ok(Some(read))
    }

    /// A part of the text that has a name. Its text stands in that around it.
    fn part(&mut self, record: &Record<'a>, flow: &Flow) -> Result<Read, Error> {
        let mut bytes = Bytes(record.body);
        let head = (|| {
            bytes.words()?;
            bytes.words()?;
            bytes.take(3)
        })();
        let mut read = Read { blocks: Vec::new(), page: None, has_break: false };
        if head.is_none() {
            self.damage();
            return Ok(read);
        }
        for own in Records::new(bytes.0) {
            match own.kind {
                b's' => {
                    let format = crate::frames::format_of(&own);
                    if format
                        .get(id::COLUMNS)
                        .is_some_and(|own| crate::pages::columns(own, flow.width).is_some())
                    {
                        self.lose(What::Section, How::Approximated);
                    }
                }
                b'N' => {
                    self.budget.depth(self.depth)?;
                    self.depth += 1;
                    let mut nodes = Records::new(own.split().map_or(&[][..], |split| split.rest.0));
                    let mut is_first = true;
                    while let Some(inner) = self.next_node(&mut nodes, flow)? {
                        self.budget.memory(inner.blocks.len() * size_of::<Block>())?;
                        read.blocks.extend(inner.blocks);
                        if std::mem::take(&mut is_first) {
                            (read.page, read.has_break) = (inner.page, inner.has_break);
                        } else if inner.page.is_some_and(|page| page.style.is_some()) {
                            self.lose(What::Section, How::Dropped);
                        }
                    }
                    self.depth -= 1;
                }
                // What comes after the text says where it is from.
                _ => break,
            }
        }
        Ok(read)
    }

    fn paragraph(&mut self, record: &Record<'a>, flow: &Flow) -> Result<Read, Error> {
        /// It has a level.
        const HAS_LEVEL: u8 = 0x10;
        let Some(mut split) = record.split() else {
            self.damage();
            return Ok(Read { blocks: Vec::new(), page: None, has_break: false });
        };
        let style = split.fixed.word().and_then(|name| self.paragraph_style(name));
        let mut numbered = Numbered::default();
        if split.flags & HAS_LEVEL != 0 {
            numbered.level = split.fixed.byte();
        }
        let Some(text) = split.rest.words() else {
            self.damage();
            return Ok(Read { blocks: Vec::new(), page: None, has_break: false });
        };
        self.budget.memory(record.body.len())?;
        self.budget.work(record.body.len())?;

        let mut own = Vec::new();
        let mut stretches = Vec::new();
        let mut marks = Vec::new();
        let mut frames = Vec::new();
        let mut records = Records::new(split.rest.0);
        for record in records.by_ref() {
            match record.kind {
                b'A' => match Stretch::of(&record) {
                    Some(stretch) if stretch.start.is_some() || stretch.end.is_some() => {
                        stretches.push(stretch)
                    }
                    Some(stretch) => own.push(stretch.attribute),
                    None => self.damage(),
                },
                b'S' => {
                    let all = Records::new(record.body).filter(|own| own.kind == b'A');
                    own.extend(all.filter_map(|own| Some(Stretch::of(&own)?.attribute)));
                }
                b'l' | b'o' => frames.extend(self.frame(&record, flow)?),
                b'K' => marks.extend(self.mark(record.body)),
                b'3' => {
                    if let Some(mut split) = record.split() {
                        let level = split.fixed.byte();
                        // The numbers of all levels up to its own.
                        let before = 2 * usize::from(level.unwrap_or(0) & 15);
                        split.rest.take(before);
                        numbered = Numbered { level, shown: split.rest.word() };
                    }
                }
                b'R' if self.version != Version::Five => {
                    if let Some(mut split) = record.split()
                        && let Some(count) = split.fixed.byte()
                    {
                        const MOST: usize = 5;
                        let levels = Numbering::levels(count, &mut split.rest, self.parts.set);
                        self.rule = levels.map(|levels| Numbering { name: None, levels }.with_usual(MOST));
                        self.begins_rule = true;
                    }
                }
                // How often the letters of the text are wrong, and the like.
                b'w' => {}
                _ => self.lose(What::Unknown, How::Dropped),
            }
        }
        if records.is_broken() {
            self.damage();
        }

        let own = self.look(&own, Some(self.paragraph));
        let below = style.map(|at| self.styles[at].look.clone()).unwrap_or_default();
        let base = if style.is_some() { below } else { self.unstyled() };
        let mut look = raise(own.over(&base));
        let level = style.and_then(|at| self.styles[at].level);
        let label = self.number(numbered, level, &look);

        let (mut inlines, mut floating) = self.inlines(text, &stretches, marks, &own, &look, flow)?;
        frames.append(&mut floating);

        let mut props = look.paras_from_edge().beyond(&base.paras_from_edge(), &self.plain.1);
        if let Some(level) = level.filter(|_| props.outline_level.is_some()) {
            props.outline_level = Some(level + 1);
        }
        let mark = look.chars.beyond(&base.chars, &self.plain.0);
        if !flow.is_main {
            // A page does not end in a cell or a frame.
            props.page_break_before = None;
        }
        if flow.is_main && look.column == Some(true) {
            inlines.insert(0, Inline::new(InlineKind::Break(Break::Column)));
        }
        let has_break = look.paras.page_break_before == Some(true) && flow.is_main;
        let mut page = look.page.take();
        if !flow.is_main {
            if page.take().is_some_and(|page| page.style.is_some()) {
                self.lose(What::Section, How::Dropped);
            }
        } else if page.as_ref().is_some_and(|page| page.style.is_some()) {
            // The new section starts the page.
            props.page_break_before = base.paras.page_break_before.map(|_| false);
        }
        let label = label.map(|item| {
            let list = &self.document.lists[item.list.0 as usize];
            self.counter.count(list, item);
            let language = look.chars.language.as_deref();
            Label { inlines: self.counter.show(list, item, &mark, language), item: Some(item) }
        });
        let id = style.map(|at| self.styles[at].id);
        let paragraph = Paragraph { style: id, props, label, inlines, mark, ..Paragraph::default() };
        let mut blocks = Vec::new();
        for frame in frames {
            blocks.extend(self.floating(frame));
        }
        // What stands beside a paragraph that starts a page is on that page too.
        let at = if has_break { 0 } else { blocks.len() };
        blocks.insert(at, Block::Paragraph(paragraph));
        self.paragraph += 1;
        Ok(Read { blocks, page, has_break })
    }

    /// What holds for paragraphs of which the style is not there.
    fn unstyled(&self) -> Look {
        Look {
            chars: self.document.default_chars.clone(),
            paras: self.document.default_paras.clone(),
            ..Look::default()
        }
    }

    /// The item of a list that a paragraph is, if it is one. Its margins are its own: files say those of a numbering there too.
    fn number(&mut self, numbered: Numbered, heading: Option<u8>, look: &Look) -> Option<Item> {
        /// The level has no number.
        const WITHOUT: u8 = 0x20;
        let is_five = self.version == Version::Five;
        let named = look.numbering.as_deref().filter(|name| !name.is_empty() && is_five);
        let numbering = match (named, heading) {
            (Some(name), _) => self.numberings.get(name).cloned(),
            (None, Some(_)) => self.headings.clone(),
            (None, None) => self.rule.clone().filter(|_| !is_five),
        };
        let level = numbered.level.or(heading.filter(|_| named.is_none()))?;
        let at = level & !WITHOUT;
        let stage = numbering.as_ref()?.levels.get(usize::from(at))?.clone()?;
        let numbering = numbering?;
        if level & WITHOUT != 0 || stage.is_silent() {
            return None;
        }
        if stage.has_picture() {
            self.lose(What::List, How::Approximated);
        }
        let id = match self.lists.get(&numbering) {
            Some(&id) => id,
            None => {
                let id = ListId(self.document.lists.len() as u32);
                self.document.lists.push(numbering.list());
                self.lists.insert(numbering, id);
                id
            }
        };
        let list = &self.document.lists[id.0 as usize];
        let start = match numbered.shown {
            Some(shown) => Some(u32::from(shown)),
            None if is_five || heading.is_some() || !self.begins_rule => None,
            None => list.levels.get(usize::from(at)).map(|level| level.start),
        };
        self.begins_rule = false;
        let start = start.filter(|&start| start != self.counter.next(list, id, at));
        Some(Item { list: id, level: at, start })
    }

    /// The mark of a bookmark. None if it is of something else.
    fn mark(&self, body: &[u8]) -> Option<Mark> {
        let mut bytes = Bytes(body);
        let kind = bytes.byte()?;
        let number = bytes.word()?;
        let at = bytes.word()?.into();
        let name = self.bookmarks.get(usize::from(number)).filter(|name| !name.is_empty())?;
        Some(Mark { at, name: name.as_str().into(), is_end: kind & 1 != 0 })
    }

    /// What the letters from here on look like.
    fn letters(&mut self, active: &[&Stretch<'a>], own: &Look, look: &Look) -> Letters {
        let direct: Vec<_> = active.iter().map(|own| own.attribute).filter(|own| own.id < id::LINK).collect();
        let said = self.look(&direct, Some(self.paragraph));
        let style = active.iter().rev().find(|own| own.attribute.id == id::CHARACTER_STYLE);
        let style = style.and_then(|own| self.character_style(Bytes(own.attribute.data).word()?));
        let of_style = style.map(|at| self.styles[at].own.clone()).unwrap_or_default();
        let full = raise(said.over(&of_style).over(look));
        // What the paragraph says itself comes after its style, and before that of the letters.
        let between = of_style.over(own).chars;
        let mut props = said.chars.over(&between.without(&of_style.chars));
        if props.position.is_some() {
            props.position = full.chars.position;
        }
        Letters {
            style: style.map(|at| self.styles[at].id),
            props,
            has_signs: full.has_signs.unwrap_or(false),
        }
    }

    /// The text of a paragraph, and the frames that hang at letters of it.
    fn inlines(
        &mut self,
        text: &'a [u8],
        stretches: &[Stretch<'a>],
        mut marks: Vec<Mark>,
        own: &Look,
        look: &Look,
        flow: &Flow,
    ) -> Result<(Vec<Inline>, Vec<Frame>), Error> {
        let mut out = Out::default();
        let mut frames = Vec::new();
        // A stretch without an end is of one letter, which stands for something else.
        let mut ranges: Vec<&Stretch<'a>> = Vec::new();
        let mut points: Vec<&Stretch<'a>> = Vec::new();
        for stretch in stretches {
            if stretch.end.is_some() { &mut ranges } else { &mut points }.push(stretch);
        }
        let start = |own: &Stretch<'_>| usize::from(own.start.unwrap_or(0));
        let end = |own: &Stretch<'_>| usize::from(own.end.unwrap_or(0)).min(text.len());
        ranges.sort_by_key(|own| start(own));
        points.sort_by_key(|own| start(own));
        marks.sort_by_key(|mark| mark.at);
        let mut cuts: Vec<usize> = ranges
            .iter()
            .flat_map(|own| [start(own), end(own)])
            .chain(points.iter().flat_map(|own| [start(own), start(own) + 1]))
            .chain(marks.iter().map(|mark| mark.at))
            .chain([0])
            .filter(|&at| at < text.len())
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        cuts.push(text.len());
        self.budget.memory(cuts.len() * size_of::<Inline>())?;

        let (mut ranges, mut points) = (ranges.into_iter().peekable(), points.into_iter().peekable());
        let mut marks = marks.into_iter().peekable();
        let mut active: Vec<&Stretch<'a>> = Vec::new();
        for (n, &from) in cuts.iter().enumerate() {
            self.budget.work(active.len() + 1)?;
            for gone in active.extract_if(.., |own| end(own) <= from) {
                match gone.attribute.id {
                    id::LINK => out.close(),
                    id::REFERENCE => out.name(self.name_in(gone), true),
                    _ => {}
                }
            }
            while let Some(mark) = marks.next_if(|mark| mark.at <= from) {
                out.name(Some(mark.name), mark.is_end);
            }
            while let Some(new) = ranges.next_if(|own| start(own) <= from) {
                if end(new) <= from {
                    continue;
                }
                match new.attribute.id {
                    id::LINK => {
                        if let Some(address) = self.address(new) {
                            if !out.open(address) {
                                self.lose(What::Field, How::Dropped);
                                continue;
                            }
                        } else {
                            continue;
                        }
                    }
                    id::REFERENCE => out.name(self.name_in(new), false),
                    id::INDEX => self.lose(What::Field, How::Dropped),
                    _ => {}
                }
                active.push(new);
            }
            let Some(&to) = cuts.get(n + 1) else { break };
            let letters = self.letters(&active, own, look);
            let mut part = &text[from..to];
            let mut is_first = true;
            while let Some(point) = points.next_if(|own| start(own) <= from) {
                let is_here = start(point) == from && text[from] == STAND_IN;
                let has_letter = std::mem::take(&mut is_first) && is_here;
                if has_letter {
                    part = &part[1..];
                }
                self.point(point, &letters, &mut out, &mut frames, flow)?;
            }
            self.text(part, &letters, &mut out);
        }
        out.close();
        Ok((out.inlines, frames))
    }

    /// Letters as text, with tabs and new lines in it.
    fn text(&mut self, bytes: &[u8], letters: &Letters, out: &mut Out) {
        let is_text = |byte: u8| !(byte < 0x20 || byte == 0x7f);
        for part in bytes.chunk_by(|&a, &b| is_text(a) && is_text(b)) {
            match part[0] {
                b'\t' => out.put(InlineKind::Tab, letters),
                b'\n' => out.put(InlineKind::LineBreak, letters),
                byte if !is_text(byte) => {}
                _ if letters.has_signs => out.text(&letters::signs(part), letters),
                _ => out.text(&letters::text(self.parts.set, part), letters),
            }
        }
    }

    /// Something that a letter stands for.
    fn point(
        &mut self,
        point: &Stretch<'a>,
        letters: &Letters,
        out: &mut Out,
        frames: &mut Vec<Frame>,
        flow: &Flow,
    ) -> Result<(), Error> {
        let data = point.attribute.data;
        match point.attribute.id {
            id::FIELD => self.field(data, letters, out),
            id::FRAME => {
                for own in Records::new(data).filter(|own| matches!(own.kind, b'l' | b'o')) {
                    let Some(mut frame) = self.frame(&own, flow)? else { continue };
                    if frame.anchor == Anchor::Letter && only_picture(&frame.blocks) {
                        if let Some(Block::Paragraph(own)) = frame.blocks.pop() {
                            for inline in own.inlines {
                                out.put(inline.kind, letters);
                            }
                        }
                    } else {
                        frames.push(frame);
                    }
                }
            }
            id::NOTE => {
                if let Some(note) = self.note(data, flow)? {
                    out.put(InlineKind::Note(note), letters);
                }
            }
            id::SOFT_HYPHEN => out.text("\u{ad}", letters),
            id::HARD_SPACE => out.text("\u{a0}", letters),
            id::REFERENCE => {
                let name = self.name_in(point);
                out.name(name.clone(), false);
                out.name(name, true);
            }
            id::INDEX => self.lose(What::Field, How::Dropped),
            // A look that ends where it begins.
            id if id < id::LINK || matches!(id, id::LINK | id::CHARACTER_STYLE) => {}
            _ => self.lose(What::Unknown, How::Dropped),
        }
        Ok(())
    }

    fn field(&mut self, data: &[u8], letters: &Letters, out: &mut Out) {
        let set = self.parts.set;
        let Some(shown) = fields::field(data, self.version, set, self.counts) else {
            self.damage();
            return;
        };
        let of = |result: &str| {
            let mut own = Out::default();
            own.text(result, letters);
            own.inlines
        };
        match shown {
            Shown::Field { kind, result, is_near } => {
                if is_near {
                    self.lose(What::Field, How::Approximated);
                }
                out.put(InlineKind::Field(Field { kind, result: of(&result) }), letters);
            }
            Shown::Text(text) => {
                if !text.is_empty() {
                    self.lose(What::Field, How::Replaced);
                    out.text(&text, letters);
                }
            }
            Shown::User(name) => {
                self.lose(What::Field, How::Replaced);
                if let Some(text) = self.users.get(&name) {
                    out.text(text, letters);
                }
            }
            Shown::Count { name, shown } => {
                let next = self.sequences.entry(name.clone()).or_insert(0);
                *next += 1;
                let shown = shown.unwrap_or_else(|| next.to_string());
                let quoted = if name.contains(' ') { format!("\"{name}\"") } else { name };
                let kind = FieldKind::Word(format!("SEQ {}", quoted.replace('\\', "")));
                out.put(InlineKind::Field(Field { kind, result: of(&shown) }), letters);
            }
            Shown::Lost(how) => self.lose(What::Field, how),
        }
    }

    /// A note at the foot of the page.
    fn note(&mut self, data: &'a [u8], flow: &Flow) -> Result<Option<NoteId>, Error> {
        let mut bytes = Bytes(data);
        let mark = bytes.word().and_then(|_| bytes.words());
        let Some(mark) = mark else {
            self.damage();
            return Ok(None);
        };
        self.budget.memory(2 * size_of::<Note>())?;
        let mark = letters::text(self.parts.set, mark);
        let number = self.document.notes.len();
        self.document.notes.push(Note::default());
        let inner = Flow { is_main: false, frame: None, ..flow.clone() };
        let blocks = self.counted_apart(bytes.0, &inner)?;
        self.document.notes[number] =
            Note { kind: NoteKind::Footnote, mark: (!mark.is_empty()).then(|| mark.into()), blocks };
        Ok(Some(NoteId(number as u32)))
    }

    /// The name that a stretch of text has.
    fn name_in(&self, own: &Stretch<'_>) -> Option<Arc<str>> {
        let name = letters::text(self.parts.set, Bytes(own.attribute.data).words()?);
        (!name.is_empty()).then(|| name.into())
    }

    /// Where a link goes.
    fn address(&self, own: &Stretch<'_>) -> Option<String> {
        let address = letters::text(self.parts.set, Bytes(own.attribute.data).words()?);
        (!address.is_empty()).then_some(address)
    }
}

/// The text of a paragraph while it is made.
#[derive(Default)]
struct Out {
    inlines: Vec<Inline>,
    /// The link that is open: where it goes, and what came before it.
    link: Option<(String, Vec<Inline>)>,
}

impl Out {
    fn put(&mut self, kind: InlineKind, letters: &Letters) {
        self.inlines.push(Inline { style: letters.style, props: letters.props.clone(), ..Inline::new(kind) });
    }

    /// Adds letters, to those before them if these look the same.
    fn text(&mut self, text: &str, letters: &Letters) {
        if text.is_empty() {
            return;
        }
        if let Some(Inline { kind: InlineKind::Text(last), props, style, .. }) = self.inlines.last_mut()
            && *props == letters.props
            && *style == letters.style
        {
            last.push_str(text);
            return;
        }
        self.put(InlineKind::Text(text.to_owned()), letters);
    }

    /// A place with a name starts or ends.
    fn name(&mut self, name: Option<Arc<str>>, is_end: bool) {
        if let Some(name) = name {
            let mark = if is_end { Bookmark::End(name) } else { Bookmark::Start(name) };
            self.inlines.push(Inline::new(InlineKind::Bookmark(mark)));
        }
    }

    /// Begins a link. False if one is open already.
    fn open(&mut self, address: String) -> bool {
        if self.link.is_some() {
            return false;
        }
        self.link = Some((address, std::mem::take(&mut self.inlines)));
        true
    }

    fn close(&mut self) {
        if let Some((address, before)) = self.link.take() {
            let result = std::mem::replace(&mut self.inlines, before);
            let field = Field { kind: FieldKind::Link(address), result };
            self.inlines.push(Inline::new(InlineKind::Field(field)));
        }
    }
}
