//! What the readers of both versions make a document with.

use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Color, Error, How, Length, Limits, Losses, Place, What};
use docmeleon_text::{
    Alignment, Block, Border, Cell, CharProps, Document, InlineKind, Label, Level, Note, NoteId, NoteKind,
    Page, ParaProps, Paragraph, Picture, PictureId, PictureKind, Row, RowHeight, Sides, Style, StyleId,
    StyleKind, Table,
};

use crate::flow::{self, Piece};
use crate::grid;
use crate::looks::{LookId, Looks, usual_chars, usual_paras};
use crate::pages::Pages;

/// The language of a document that says nothing of it.
const LANGUAGE: &str = "ko-KR";
/// The size of letters of which nothing is said.
const SIZE: Length = Length::points(10);

/// A document in the making.
pub(crate) struct Kit {
    pub(crate) document: Document,
    pub(crate) losses: Losses,
    pub(crate) budget: Budget,
    pub(crate) pages: Pages,
    pub(crate) looks: Looks,
    /// What each style comes to with what holds for the whole document.
    styles: Vec<(CharProps, ParaProps)>,
    /// What a look says beyond a style.
    beyond: HashMap<(u32, LookId), CharProps>,
    /// How many footnotes and endnotes there are so far.
    notes: [u32; 2],
    usual: (CharProps, ParaProps),
}

/// A paragraph without what is in it.
pub(crate) struct Head {
    pub(crate) style: u32,
    pub(crate) props: ParaProps,
    /// How its end looks.
    pub(crate) mark: LookId,
    pub(crate) label: Option<Label>,
}

/// A box with text.
#[derive(Clone, Debug, Default)]
pub(crate) struct Frame {
    pub(crate) width: Length,
    pub(crate) height: Length,
    pub(crate) borders: Sides<Option<Border>>,
    pub(crate) fill: Color,
    pub(crate) padding: Sides<Length>,
}

/// Where a table or a box stands between the edges of the text.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Stand {
    pub(crate) alignment: Alignment,
    pub(crate) left: Length,
}

impl Kit {
    pub(crate) fn new(page: Page, default_tab: Length, limits: &Limits) -> Kit {
        let default_chars =
            CharProps { size: Some(SIZE), language: Some(LANGUAGE.into()), ..CharProps::default() };
        Kit {
            document: Document {
                default_chars,
                default_tab: Some(default_tab),
                shared_room: false,
                ..Document::default()
            },
            losses: Losses::new(),
            budget: Budget::new(limits),
            pages: Pages::new(page),
            looks: Looks::default(),
            styles: Vec::new(),
            beyond: HashMap::new(),
            notes: [0; 2],
            usual: (usual_chars(), usual_paras()),
        }
    }

    pub(crate) fn lose(&mut self, what: What, how: How) {
        self.losses.add(what, how, Place::Document);
    }

    /// Counts a loss unless all is well.
    pub(crate) fn lose_unless(&mut self, is_well: bool, what: What, how: How) {
        if !is_well {
            self.lose(what, how);
        }
    }

    /// Adds a style. They have the numbers that the file gives them.
    pub(crate) fn style(
        &mut self,
        name: String,
        kind: StyleKind,
        next: Option<u32>,
        chars: LookId,
        paras: ParaProps,
    ) -> Result<(), Error> {
        let (usual_chars, usual_paras) = &self.usual;
        let tabs = paras.tabs.as_ref().map_or(0, |tabs| 2 * size_of_val(&tabs[..]));
        self.budget.memory(2 * size_of::<Style>() + name.len() + tabs)?;
        let full = self.looks.get(chars).over(&self.document.default_chars);
        let is_paragraph = kind == StyleKind::Paragraph;
        self.document.styles.push(Style {
            name,
            kind,
            next: next.map(StyleId),
            chars: full.beyond(&self.document.default_chars, usual_chars),
            paras: match is_paragraph {
                true => paras.beyond(&ParaProps::default(), usual_paras),
                false => ParaProps::default(),
            },
            ..Style::default()
        });
        self.styles.push((full, paras));
        Ok(())
    }

    fn style_of(&self, number: u32) -> Option<StyleId> {
        let style = self.document.styles.get(number as usize)?;
        (style.kind == StyleKind::Paragraph).then_some(StyleId(number))
    }

    /// What a look says beyond a style.
    fn chars(&mut self, style: u32, look: LookId) -> Result<(), Error> {
        if !self.beyond.contains_key(&(style, look)) {
            self.budget.memory(4 * size_of::<CharProps>())?;
            let base = match self.style_of(style) {
                Some(_) => &self.styles[style as usize].0,
                None => &self.document.default_chars,
            };
            let beyond = self.looks.get(look).beyond(base, &self.usual.0);
            self.beyond.insert((style, look), beyond);
        }
        Ok(())
    }

    /// Makes blocks of a paragraph.
    pub(crate) fn paragraph(
        &mut self,
        head: Head,
        pieces: Vec<Piece>,
        out: &mut Vec<Block>,
    ) -> Result<(), Error> {
        let Head { style, props, mark, mut label } = head;
        self.chars(style, mark)?;
        for piece in &pieces {
            match piece {
                Piece::Inline(_, look) => self.chars(style, *look)?,
                Piece::Link(_, shown) => {
                    for piece in shown {
                        if let Piece::Inline(_, look) = piece {
                            self.chars(style, *look)?;
                        }
                    }
                }
                Piece::Blocks(_) => {}
            }
        }
        let id = self.style_of(style);
        let none = ParaProps::default();
        let base = id.map_or(&none, |id| &self.styles[id.0 as usize].1);
        let tabs = props.tabs.as_ref().map_or(0, |tabs| 2 * size_of_val(&tabs[..]));
        self.budget.memory(tabs)?;
        let props = props.beyond(base, &self.usual.1);
        let beyond = &self.beyond;
        let mut chars = |look: LookId| beyond.get(&(style, look)).cloned().unwrap_or_default();
        let mark = chars(mark);
        for inline in label.iter_mut().flat_map(|label| &mut label.inlines) {
            inline.props = Level::default().label_props(&mark);
        }
        let paragraph = Paragraph { style: id, props, label, mark, ..Paragraph::default() };
        flow::blocks(paragraph, pieces, &mut chars, &mut self.budget, out)
    }

    /// Takes a picture as it is, if it is of a kind that a document can have.
    pub(crate) fn picture(&mut self, data: &[u8], name: &str) -> Result<Option<PictureId>, Error> {
        let Some((kind, data)) = PictureKind::in_file(data, name) else {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        self.budget.memory(data.len() + 2 * size_of::<Picture>())?;
        let id = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind, data: Arc::from(data) });
        Ok(Some(id))
    }

    /// Takes a note, and the number that the file has for it.
    pub(crate) fn note(&mut self, kind: NoteKind, number: u32, blocks: Vec<Block>) -> Result<Piece, Error> {
        self.budget.memory(2 * size_of::<Note>())?;
        let endnote = kind == NoteKind::Endnote;
        let numbers = if endnote { &mut self.document.endnotes } else { &mut self.document.footnotes };
        let count = &mut self.notes[usize::from(endnote)];
        if *count == 0 {
            numbers.start = number.max(1);
        }
        let expected = numbers.start.saturating_add(*count);
        *count += 1;
        self.lose_unless(number == expected, What::Note, How::Approximated);
        let id = NoteId(self.document.notes.len() as u32);
        self.document.notes.push(Note { kind, mark: None, blocks });
        Ok(Piece::Inline(InlineKind::Note(id), 0))
    }

    /// A box with text: a table of one cell if something of the box shows, and only its text otherwise.
    pub(crate) fn boxed(
        &mut self,
        blocks: Vec<Block>,
        frame: Frame,
        stand: Stand,
    ) -> Result<Vec<Block>, Error> {
        let Frame { width, height, borders, fill, padding } = frame;
        let shows = fill != Color::Auto || borders != Sides::default();
        if !shows || width <= Length::ZERO {
            return Ok(blocks);
        }
        self.budget.memory(size_of::<Row>() + size_of::<Cell>() + 2 * size_of::<Block>())?;
        let blocks = if blocks.is_empty() { grid::nothing() } else { blocks };
        let cell = Cell { width, borders, fill, blocks, ..Cell::default() };
        let row = Row {
            cells: vec![cell],
            alignment: stand.alignment,
            left: stand.left,
            height: RowHeight::AtLeast(height),
            padding,
            ..Row::default()
        };
        Ok(vec![Block::Table(Table { rows: vec![row] })])
    }

    /// The document, when all of its text is there.
    pub(crate) fn finish(mut self) -> Result<(Document, Losses), Error> {
        let (sections, even_pages_differ) = self.pages.finish(&mut self.budget)?;
        self.document.sections = sections;
        self.document.even_pages_differ = even_pages_differ;
        if let Some(section) = self.document.sections.first_mut().filter(|s| s.blocks.is_empty()) {
            section.blocks = grid::nothing();
        }
        Ok((self.document, self.losses))
    }
}
