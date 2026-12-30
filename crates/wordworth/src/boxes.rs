//! What stands on the pages beside the text: boxes with text, tables, pictures and drawings.

use docmeleon_core::{Error, How, What};
use docmeleon_packing::iff::Chunks;
use docmeleon_text::{Block, Inline, Paragraph};

use crate::file::{Spot, WOWO, long, name, word};
use crate::flow::At;
use crate::read::{Reader, Text};

/// What a box or a table comes to, and where it is.
pub(crate) struct Placed {
    at: At,
    left: i64,
    blocks: Vec<Block>,
}

/// Puts each of them behind the paragraph that it is beside, by where that begins.
pub(crate) fn among(blocks: Vec<Block>, places: &[At], mut placed: Vec<Placed>) -> Vec<Block> {
    placed.sort_by_key(|placed| (placed.at, placed.left));
    let mut placed = placed.into_iter().peekable();
    let mut out = Vec::with_capacity(blocks.len() + placed.len());
    for (number, block) in blocks.into_iter().enumerate() {
        out.push(block);
        let next = places.get(number + 1);
        while let Some(placed) = placed.next_if(|placed| next.is_some_and(|next| placed.at < *next)) {
            out.extend(placed.blocks);
        }
    }
    out.extend(placed.flat_map(|placed| placed.blocks));
    out
}

/// The heads of what has its text or its cells in a form behind it.
enum Head<'a> {
    Box(&'a [u8]),
    Table(&'a [u8]),
}

impl Reader {
    /// Reads a form `GTID`: what is on all pages, and then a form for each page.
    pub(crate) fn pages_of_boxes(
        &mut self,
        chunks: Chunks<'_>,
        placed: &mut Vec<Placed>,
    ) -> Result<(), Error> {
        let mut page = 0;
        for chunk in chunks {
            match chunk.form() {
                Some(form) if form.name == *b"GTMP" => self.boxes(form.chunks, 0, 1, placed)?,
                Some(form) if form.name == *b"GTIP" => {
                    self.boxes(form.chunks, page, 1, placed)?;
                    page = page.saturating_add(1);
                }
                _ => self.lose(What::Unknown, How::Dropped, chunk.place),
            }
        }
        Ok(())
    }

    /// Reads what is on one page.
    fn boxes(
        &mut self,
        chunks: Chunks<'_>,
        page: u32,
        depth: usize,
        placed: &mut Vec<Placed>,
    ) -> Result<(), Error> {
        self.budget.depth(depth)?;
        let mut head = None;
        for chunk in chunks {
            let mut put = |reader: &mut Reader, spot: Spot, blocks: Vec<Block>| -> Result<(), Error> {
                reader.budget.memory(size_of::<Placed>())?;
                let column = reader.sheet.column(spot.left + spot.width / 2);
                let at = At { page, column, down: (spot.top - reader.sheet.top).max(0) };
                placed.push(Placed { at, left: spot.left, blocks });
                Ok(())
            };
            match &chunk.name {
                b"WOWO" => head = Some(Head::Box(chunk.data)),
                b"TABL" => head = Some(Head::Table(chunk.data)),
                b"PTXT" => {
                    // Letters that are drawn, up to the size of the box.
                    let spot = Spot::of(chunk.data);
                    let len = usize::from(word(chunk.data, 38));
                    let letters = chunk.data.get(40..).unwrap_or_default();
                    let letters = name(&letters[..len.min(letters.len())]);
                    self.lose(What::Object, How::Approximated, chunk.place);
                    self.budget.memory(size_of::<Paragraph>() + 2 * letters.len())?;
                    let inlines = vec![Inline::text(letters)];
                    put(self, spot, vec![Block::Paragraph(Paragraph { inlines, ..Paragraph::default() })])?;
                }
                b"PICT" => self.lose(What::Picture, How::Dropped, chunk.place),
                // That something is a group; what is in it follows.
                b"GROU" => {}
                b"MPLK" | b"WMRK" => {}
                b"FORM" => {
                    let Some(form) = chunk.form() else { continue };
                    match (&form.name, head.take()) {
                        (&WOWO, Some(Head::Box(head))) => {
                            let spot = Spot::of(head);
                            if let Some(blocks) = self.a_box(head, spot, form.chunks)? {
                                self.lose(What::Object, How::Approximated, chunk.place);
                                put(self, spot, blocks)?;
                            }
                        }
                        (b"OA09", Some(Head::Table(head))) => {
                            if let Some(table) = self.table(head, form.chunks)? {
                                self.lose(What::Object, How::Approximated, chunk.place);
                                put(self, Spot::of(head), vec![Block::Table(table)])?;
                            }
                        }
                        (b"OBJF" | b"GROU", _) => self.boxes(form.chunks, page, depth + 1, placed)?,
                        _ => self.lose(What::Unknown, How::Dropped, chunk.place),
                    }
                }
                _ => self.lose(What::Object, How::Dropped, chunk.place),
            }
        }
        Ok(())
    }

    /// The paragraphs of a box, unless there are no letters in it.
    fn a_box(&mut self, head: &[u8], spot: Spot, chunks: Chunks<'_>) -> Result<Option<Vec<Block>>, Error> {
        let mut text = Text::new(self.sheet.frame_of(spot));
        self.story(&mut text, chunks)?;
        if !text.has_letters {
            return Ok(None);
        }
        // Light letters are only to be seen on what is behind them.
        if let Some(fill) = self.fill(long(head, 44)) {
            for block in &mut text.blocks {
                if let Block::Paragraph(paragraph) = block {
                    paragraph.props.background = Some(fill);
                }
            }
        }
        Ok(Some(text.blocks))
    }

    /// Reads a text that stands by itself.
    pub(crate) fn story(&mut self, text: &mut Text, mut chunks: Chunks<'_>) -> Result<(), Error> {
        while let Some(chunk) = chunks.next() {
            if !self.is_text(text, chunk, &mut chunks)? {
                self.lose(What::Unknown, How::Dropped, chunk.place);
            }
        }
        Ok(())
    }
}
