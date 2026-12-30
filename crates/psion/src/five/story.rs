//! From a text and how it looks to paragraphs.

use std::collections::HashMap;

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, What};
use docmeleon_packing::windows_font;
use docmeleon_text::{
    Block, Break, CharProps, Counter, Document, Field, FieldKind, Inline, InlineKind, Item, Label, LabelEnd,
    LabelPart, Level, List, ListId, NumberKind, ParaProps, Paragraph, Picture, PictureId, PictureKind,
    PlacedPicture, Sides, StyleId, TabStop,
};

use super::looks::{Bullet, Stands, USUAL_TABS, decode};
use super::objects::Dots;
use super::parts::{self, Band, Layout, Object, Parts, Shows, Styles};

/// The sign at the end of a paragraph.
const END: u8 = 6;
const TAB: u8 = 9;
/// The sign where an object stands.
const OBJECT: u8 = 0x0e;

/// Makes paragraphs of the texts of a file.
pub(crate) struct Story<'a> {
    parts: &'a Parts<'a>,
    styles: &'a Styles,
    document: Document,
    budget: Budget,
    losses: Losses,
    lists: HashMap<Bullet, ListId>,
    counter: Counter,
    /// Pictures by where they are in the file: a text may have one twice.
    pictures: HashMap<usize, Option<PictureId>>,
    /// How wide the text is.
    width: Length,
}

/// How far tab stops are apart in the most of the paragraphs that have a tab: a document has one such distance for all of them.
pub(crate) fn usual_tabs(
    text: &[u8],
    layout: &Layout,
    styles: &Styles,
    budget: &mut Budget,
) -> Result<Length, Error> {
    budget.work(text.len())?;
    let normal = styles.normal.0.tab_width;
    let mut counts: HashMap<Length, usize> = HashMap::new();
    let mut start = 0;
    for shape in &layout.shapes {
        let end = shape.end.min(text.len());
        if text.get(start..end).is_some_and(|text| text.contains(&TAB)) {
            let own = layout.stands[shape.stands].tab_width;
            let style =
                styles.number(shape.style).checked_sub(1).and_then(|at| styles.others[at].stands.tab_width);
            budget.memory(size_of::<Length>() + size_of::<usize>())?;
            *counts.entry(own.or(style).or(normal).unwrap_or(USUAL_TABS)).or_default() += 1;
        }
        start = end;
    }
    let most = counts.into_iter().filter(|(width, _)| LIKELY_TABS.contains(width));
    // Of two that are as common the narrow one: this has to come out the same each time.
    let most = most.max_by_key(|&(width, count)| (count, std::cmp::Reverse(width))).map(|(width, _)| width);
    Ok(most.or(normal).filter(|width| LIKELY_TABS.contains(width)).unwrap_or(USUAL_TABS))
}

/// Tab stops at even distances are so far apart.
const LIKELY_TABS: std::ops::RangeInclusive<Length> = Length::twips(20)..=Length::twips(22 * 1440);

/// No paragraph gets more tab stops at even distances.
const MOST_STOPS: i64 = 60;

/// Letters that look alike, and where in the file they are.
#[derive(Clone, Copy, Debug)]
struct Part<'a> {
    text: &'a [u8],
    place: usize,
    /// Their font has signs in place of letters.
    has_signs: bool,
}

/// What is beneath a paragraph.
struct Below<'a> {
    stands: Stands,
    /// With what the document says itself.
    paras: ParaProps,
    chars: CharProps,
    style: StyleId,
    /// What a header says of itself, which is said in its paragraphs.
    own: Option<&'a (Stands, CharProps)>,
}

impl<'a> Story<'a> {
    pub(crate) fn new(
        parts: &'a Parts<'a>,
        styles: &'a Styles,
        document: Document,
        budget: Budget,
        losses: Losses,
        width: Length,
    ) -> Story<'a> {
        let (lists, pictures) = (HashMap::new(), HashMap::new());
        Story { parts, styles, document, budget, losses, lists, counter: Counter::new(), pictures, width }
    }

    pub(crate) fn finish(self) -> (Document, Losses) {
        (self.document, self.losses)
    }

    fn lose(&mut self, what: What, how: How, place: usize) {
        self.losses.add(what, how, Place::Byte(place as u64));
    }

    /// The paragraphs of a header or a footer; none if nothing is in it.
    pub(crate) fn band(&mut self, band: &Band<'_>) -> Result<Option<Vec<Block>>, Error> {
        if band.is_cut {
            self.lose(What::Damage, How::Dropped, band.place);
        }
        if band.text.iter().all(|&byte| byte == END || byte == b' ') {
            return Ok(None);
        }
        self.text(band.text, band.place, &band.layout, &band.fields, Some(&band.base)).map(Some)
    }

    /// The paragraphs of a text that is at a place in the file. `base` is what holds for all of it.
    pub(crate) fn text(
        &mut self,
        text: &[u8],
        place: usize,
        layout: &Layout,
        fields: &[parts::Field],
        base: Option<&(Stands, CharProps)>,
    ) -> Result<Vec<Block>, Error> {
        self.budget.work(text.len() + layout.shapes.len() + layout.runs.len())?;
        let len = layout.shapes.last().map_or(text.len(), |shape| shape.end);
        let mut is_damaged = len != text.len();
        let mut blocks = Vec::new();
        let (mut shapes, mut runs) = (&layout.shapes[..], &layout.runs[..]);
        let mut fields = fields;
        // After the last sign for the end of one there is no other.
        let body = text.strip_suffix(&[END]).unwrap_or(text);
        let mut start = 0;
        for line in body.split(|&byte| byte == END) {
            self.budget.memory(size_of::<Block>())?;
            let end = start + line.len();
            while shapes.len() > 1 && shapes[0].end <= start {
                shapes = &shapes[1..];
            }
            let shape = shapes.first();
            is_damaged |= shape.is_some_and(|shape| shape.end != end + 1 && shape.end != text.len());
            let below = self.below(shape.map_or(0, |shape| shape.style), base);
            let own = shape.map(|shape| &layout.stands[shape.stands]);
            let mut paragraph = self.paragraph(own, &below, line.contains(&TAB))?;
            let props = |chars: Option<&CharProps>| {
                let own = below.own.map(|(_, chars)| chars);
                match (chars, own) {
                    (Some(chars), Some(own)) => chars.over(own),
                    (Some(chars), None) => chars.clone(),
                    (None, own) => own.cloned().unwrap_or_default(),
                }
                .without(&below.chars)
            };
            let mut at = start;
            while at < end {
                while runs.first().is_some_and(|run| run.end <= at) {
                    runs = &runs[1..];
                }
                while fields.first().is_some_and(|field| field.end <= at) {
                    fields = &fields[1..];
                }
                let run = runs.first();
                let mut stop = run.map_or(end, |run| run.end.min(end));
                let chars = run.map(|run| &layout.chars[run.chars]);
                let fonts = [chars, below.own.map(|(_, chars)| chars), Some(&below.chars)];
                let font = fonts.into_iter().flatten().find_map(|chars| chars.font.as_deref());
                let has_signs = font.is_some_and(windows_font::has_signs);
                let props = props(chars);
                self.budget.memory(size_of::<Inline>() + 64)?;
                match fields.first().filter(|field| field.start <= at) {
                    Some(field) => {
                        stop = field.end.min(end);
                        let mut result = Vec::new();
                        let part = Part { text: &text[at..stop], place: place + at, has_signs };
                        self.letters(part, &CharProps::default(), None, &mut result)?;
                        self.field(field.what, result, props, place + at, &mut paragraph.inlines);
                    }
                    None => {
                        if let Some(field) = fields.first() {
                            stop = stop.min(field.start);
                        }
                        let object = run.and_then(|run| run.object);
                        let part = Part { text: &text[at..stop], place: place + at, has_signs };
                        self.letters(part, &props, object, &mut paragraph.inlines)?;
                    }
                }
                at = stop;
            }
            // The sign at the end has a look as well.
            while runs.first().is_some_and(|run| run.end <= end) {
                runs = &runs[1..];
            }
            paragraph.mark = props(runs.first().map(|run| &layout.chars[run.chars]));
            self.label(&mut paragraph, &below)?;
            blocks.push(Block::Paragraph(paragraph));
            start = end + 1;
        }
        if is_damaged {
            self.lose(What::Damage, How::Approximated, place);
        }
        Ok(blocks)
    }

    /// What is beneath a paragraph of a style.
    fn below<'b>(&self, style: u8, own: Option<&'b (Stands, CharProps)>) -> Below<'b> {
        let number = self.styles.number(style);
        let (stands, chars) = &self.styles.normal;
        let (stands, chars) = match number.checked_sub(1).map(|at| &self.styles.others[at]) {
            Some(other) => (other.stands.over(stands), other.chars.over(chars)),
            None => (stands.clone(), chars.clone()),
        };
        let paras = self.document.paras_of_style(Some(StyleId(number as u32)));
        Below { stands, paras, chars, style: StyleId(number as u32), own }
    }

    /// A paragraph with how it stands.
    fn paragraph(
        &mut self,
        own: Option<&Stands>,
        below: &Below<'_>,
        has_tab: bool,
    ) -> Result<Paragraph, Error> {
        let said = match (own, below.own) {
            (Some(own), Some((base, _))) => own.over(base),
            (Some(own), None) => own.clone(),
            (None, base) => base.map(|(stands, _)| stands.clone()).unwrap_or_default(),
        };
        self.budget.memory(said.len() + below.stands.len())?;
        self.budget.work(said.len() + below.stands.len())?;
        let full = said.over(&below.stands);
        let mut props = said.props(&full).without(&below.paras);
        let width = full.tab_width.unwrap_or(USUAL_TABS);
        if has_tab && self.document.default_tab != Some(width) && LIKELY_TABS.contains(&width) {
            // The whole document has one distance, so that this paragraph has to say each of its own.
            let stops = props.tabs.get_or_insert_with(|| full.stops());
            let last = stops.last().map_or(Length::ZERO, |stop| stop.position);
            let own = (1..=MOST_STOPS).map(|at| width.scaled(at, 1));
            let own = own.take_while(|at| *at <= self.width).filter(|at| *at > last);
            stops.extend(own.map(|position| TabStop { position, ..TabStop::default() }));
            self.budget.memory(stops.len() * size_of::<TabStop>())?;
        }
        let mut paragraph = Paragraph { style: Some(below.style), props, ..Paragraph::default() };
        if let Some(bullet) = full.sign() {
            let list = self.list(bullet)?;
            let item = Some(Item { list, level: 0, start: None });
            paragraph.label = Some(Label { inlines: Vec::new(), item });
        }
        Ok(paragraph)
    }

    /// The list with a sign.
    fn list(&mut self, bullet: &Bullet) -> Result<ListId, Error> {
        if let Some(&list) = self.lists.get(bullet) {
            return Ok(list);
        }
        let list = ListId(self.document.lists.len() as u32);
        self.budget.memory(size_of::<List>() + size_of::<Level>() + size_of::<Bullet>() + 200)?;
        let font = bullet.font.as_str();
        let sign = decode(&[bullet.sign], windows_font::has_signs(font)).into_owned();
        let chars = CharProps {
            // The program's own name for its font without serifs, which has the usual signs.
            font: (!font.is_empty() && font != "Swiss").then(|| font.into()),
            size: Some(bullet.size),
            color: Some(bullet.color),
            ..CharProps::default()
        };
        let level = Level {
            kind: NumberKind::None,
            label: vec![LabelPart::Text(if sign.contains(char::is_control) {
                "•".to_owned()
            } else {
                sign
            })],
            after: if bullet.is_beside { LabelEnd::Tab } else { LabelEnd::Nothing },
            chars,
            ..Level::default()
        };
        self.document.lists.push(List { levels: vec![level], ..List::default() });
        self.lists.insert(bullet.clone(), list);
        Ok(list)
    }

    /// Fills in what stands before a paragraph that is ready.
    fn label(&mut self, paragraph: &mut Paragraph, below: &Below<'_>) -> Result<(), Error> {
        let Some(label) = &mut paragraph.label else { return Ok(()) };
        let Some(item) = label.item else { return Ok(()) };
        self.budget.memory(2 * size_of::<Inline>() + 8)?;
        let list = &self.document.lists[item.list.0 as usize];
        self.counter.count(list, item);
        label.inlines = self.counter.show(list, item, &paragraph.mark.over(&below.chars), None);
        Ok(())
    }

    fn field(
        &mut self,
        what: Shows,
        result: Vec<Inline>,
        props: CharProps,
        place: usize,
        out: &mut Vec<Inline>,
    ) {
        let kind = match what {
            Shows::Page => FieldKind::PageNumber,
            Shows::Pages => FieldKind::PageCount,
            Shows::Name => FieldKind::Word("FILENAME".to_owned()),
            Shows::When { day: true, time } => {
                if time {
                    self.lose(What::Field, How::Approximated, place);
                }
                FieldKind::Date
            }
            Shows::When { .. } => FieldKind::Time,
            Shows::Unknown => {
                self.lose(What::Field, How::Replaced, place);
                out.extend(result.into_iter().map(|inline| Inline { props: props.clone(), ..inline }));
                return;
            }
        };
        out.push(Inline { props, ..Inline::new(InlineKind::Field(Field { kind, result })) });
    }

    /// Letters that look alike.
    fn letters(
        &mut self,
        Part { text, place, has_signs }: Part<'_>,
        props: &CharProps,
        object: Option<Object>,
        out: &mut Vec<Inline>,
    ) -> Result<(), Error> {
        self.budget.memory(3 * text.len())?;
        let mut push = |kind: InlineKind| out.push(Inline { props: props.clone(), ..Inline::new(kind) });
        let mut object = object;
        let mut now = String::new();
        let mut next = place;
        // Letters that follow each other are one part, and each sign is one.
        for part in text.chunk_by(|a, b| *a >= b' ' && *b >= b' ') {
            let place = next;
            next += part.len();
            let kind = match part[0] {
                b' '.. => {
                    now.push_str(&decode(part, has_signs));
                    continue;
                }
                sign @ (0x0b | 0x0c | 0x0f | 0x10) => {
                    now.push(match sign {
                        0x0b => '\u{2011}',
                        0x0c => '\u{ad}',
                        0x0f => ' ',
                        _ => '\u{a0}',
                    });
                    continue;
                }
                7 => InlineKind::LineBreak,
                8 => InlineKind::Break(Break::Page),
                9 | 0x0a => InlineKind::Tab,
                OBJECT => match self.object(object.take(), place)? {
                    Some(picture) => InlineKind::Picture(picture),
                    None => continue,
                },
                // What the program does not show: a file from DOS has it before each end of a paragraph.
                0 | 0x0d => continue,
                _ => {
                    self.lose(What::Character, How::Dropped, place);
                    continue;
                }
            };
            self.budget.memory(2 * size_of::<Inline>() + 64)?;
            if !now.is_empty() {
                push(InlineKind::Text(std::mem::take(&mut now)));
            }
            push(kind);
        }
        if !now.is_empty() {
            push(InlineKind::Text(now));
        }
        Ok(())
    }

    /// What stands in the text for an object: a sketch is a picture, and of others there is nothing.
    fn object(&mut self, object: Option<Object>, place: usize) -> Result<Option<PlacedPicture>, Error> {
        let Some(object) = object else {
            self.lose(What::Object, How::Dropped, place);
            return Ok(None);
        };
        let id = match self.pictures.get(&object.place) {
            Some(id) => *id,
            None => {
                let id = self.sketch(object.place)?;
                self.budget.memory(64)?;
                self.pictures.insert(object.place, id);
                id
            }
        };
        let Some(picture) = id else {
            self.lose(What::Object, How::Dropped, place);
            return Ok(None);
        };
        let [width, height] =
            [object.width, object.height].map(|side| Some(side).filter(|n| *n > Length::ZERO));
        Ok(Some(PlacedPicture { picture, width, height, crop: Sides::default(), description: None }))
    }

    /// The picture of a sketch, if it is one.
    fn sketch(&mut self, place: usize) -> Result<Option<PictureId>, Error> {
        let Some(dots) = Dots::of(self.parts, place) else { return Ok(None) };
        self.budget.work(2 * dots.dib_len())?;
        self.budget.memory(2 * dots.dib_len())?;
        if dots.is_cut {
            self.lose(What::Picture, How::Approximated, place);
        }
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind: PictureKind::Dib, data: dots.to_dib().into() });
        Ok(Some(id))
    }
}
