//! Frames: texts, tables and pictures beside the text, in it, and in cells.

use std::borrow::Cow;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::bitmap::Bitmap;
use docmeleon_packing::ole1;
use docmeleon_text::{
    Alignment, Block, Inline, InlineKind, ParaProps, Paragraph, Picture, PictureId, PictureKind,
    PlacedPicture, Sides,
};

use crate::codes::number;
use crate::file::{Node, Parts};
use crate::read::{Flow, Reader};

/// Bits of a frame.
const ON_MORE_PAGES: i64 = 0x100;
const ON_ODD_PAGES: i64 = 0x2000;
const ON_EVEN_PAGES: i64 = 0x40_0000;
const IN_TEXT: i64 = 0x8_0000;

/// A frame of the file.
pub(crate) struct Frame<'a> {
    node: &'a Node<'a>,
    is_read: bool,
    /// A text names it.
    is_named: bool,
}

/// Frames of a page that stand by themselves, all in its upper or all in its lower half.
pub(crate) struct Beside {
    /// The first paragraph of the page, or for the lower half that of the next one.
    pub(crate) start: usize,
    pub(crate) is_below: bool,
    frames: Vec<usize>,
}

impl<'a> Frame<'a> {
    fn flags(&self) -> i64 {
        self.node.number(1)
    }

    /// Its edges on the page: left, top, right and bottom.
    fn edges(&self) -> [i64; 4] {
        [2, 3, 4, 5].map(|line| self.node.number(line).clamp(-200_000, 200_000))
    }
}

/// The frames of a file.
pub(crate) struct Frames<'a> {
    all: Vec<Frame<'a>>,
    /// The places of those that hang in a text: marks there name them by their place in this list.
    in_text: Vec<usize>,
    /// Those of the others. Cells of tables name them by their place in this list.
    free: Vec<usize>,
}

impl<'a> Frames<'a> {
    pub(crate) fn of(parts: &'a Parts<'a>, data: &[u8]) -> Frames<'a> {
        let of = |node| Frame { node, is_read: false, is_named: false };
        let mut all: Vec<_> = parts.nodes.iter().filter(|node| node.name == b"frm").map(of).collect();
        let (in_text, free): (Vec<_>, Vec<_>) =
            (0..all.len()).partition(|&at| all[at].flags() & IN_TEXT != 0);
        for (at, mark) in data.windows(3).enumerate() {
            if matches!(mark, b"<:t" | b"<:A")
                && let Some(frame) = place(&in_text, number(&data[at + 3..]))
            {
                all[frame].is_named = true;
            }
        }
        let tables = parts.nodes.iter().filter_map(|node| node.child("tbl"));
        for cell in tables.filter_map(|table| table.child("data")).flat_map(|data| &data.cells) {
            if let Some(frame) = cell.frame().and_then(|at| place(&free, at)) {
                all[frame].is_named = true;
            }
        }
        Frames { all, in_text, free }
    }
}

/// What a list has at a place.
fn place(list: &[usize], at: i64) -> Option<usize> {
    usize::try_from(at).ok().and_then(|at| list.get(at)).copied()
}

impl<'a> Reader<'a> {
    /// The frames that stand by themselves, in the order in which a page is read: those of its upper half, its text, and the others.
    /// `pages` has the first paragraph of each page after the first.
    pub(crate) fn free_frames(&self, pages: &[usize], height: i64) -> Vec<Beside> {
        let mut free = Vec::new();
        for (at, frame) in self.frames.all.iter().enumerate().filter(|(_, frame)| !frame.is_named) {
            let [left, top, _, bottom] = frame.edges();
            let page = usize::try_from(frame.node.number(0)).unwrap_or(1).max(1);
            // By page, half and then from the top.
            free.push(((page, top + bottom > height), (top, left), at));
        }
        free.sort_unstable();
        let mut beside: Vec<Beside> = Vec::new();
        let mut last = None;
        for ((page, is_below), _, at) in free {
            if last != Some((page, is_below)) {
                last = Some((page, is_below));
                let page = if is_below { page } else { page - 1 };
                let start = if page == 0 { 0 } else { pages.get(page - 1).copied().unwrap_or(usize::MAX) };
                beside.push(Beside { start, is_below, frames: Vec::new() });
            }
            if let Some(last) = beside.last_mut() {
                last.frames.push(at);
            }
        }
        beside
    }

    /// What stands in frames beside the text.
    pub(crate) fn beside(&mut self, beside: &Beside, flow: &Flow) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        for &at in &beside.frames {
            let what = self.what(at);
            let inside = self.frame(at, flow)?;
            if !inside.is_empty() {
                self.lose(what, How::Approximated);
            }
            blocks.extend(inside);
        }
        Ok(blocks)
    }

    /// What a frame is.
    fn what(&self, at: usize) -> What {
        let node = self.frames.all[at].node;
        match () {
            () if node.child("tbl").is_some() => What::Table,
            () if node.child("isd").is_some() => What::Picture,
            () => What::Object,
        }
    }

    /// Where the pictures are by their numbers.
    pub(crate) fn number_pictures(&mut self) {
        for (at, object) in self.parts.objects.iter().enumerate() {
            self.objects.entry(object.number).or_insert(at);
        }
    }

    /// What stands in the frame that a mark in the text names.
    pub(crate) fn frame_in_text(&mut self, at: i64, flow: &Flow) -> Result<Vec<Block>, Error> {
        self.named_frame(place(&self.frames.in_text, at), flow)
    }

    /// What stands in the frame that a cell names.
    pub(crate) fn frame_in_cell(&mut self, at: i64, flow: &Flow) -> Result<Vec<Block>, Error> {
        self.named_frame(place(&self.frames.free, at), flow)
    }

    fn named_frame(&mut self, at: Option<usize>, flow: &Flow) -> Result<Vec<Block>, Error> {
        if let Some(at) = at {
            return self.frame(at, flow);
        }
        self.damage();
        Ok(Vec::new())
    }

    /// What stands in a frame, which comes only once.
    fn frame(&mut self, at: usize, flow: &Flow) -> Result<Vec<Block>, Error> {
        let frame = &mut self.frames.all[at];
        if std::mem::replace(&mut frame.is_read, true) {
            return Ok(Vec::new());
        }
        let (node, flags, [left, top, right, bottom]) = (frame.node, frame.flags(), frame.edges());
        if flags & (ON_MORE_PAGES | ON_ODD_PAGES | ON_EVEN_PAGES) != 0 {
            self.lose(What::Object, How::Approximated);
        }
        let mut size = [right - left, bottom - top];
        let layout = node.child("frmlay");
        if let Some(layout) = layout {
            // Room within its edges.
            size[0] -= layout.number(3).max(0) + layout.number(7).max(0);
            size[1] -= layout.number(4).max(0) + layout.number(6).max(0);
        }
        let mut inner = flow.inner();
        inner.tabs = layout.map_or_else(Vec::new, crate::pages::tabs);
        let is_table = node.child("tbl").is_some();
        let start =
            if flags & IN_TEXT == 0 && is_table { Length::twips(left) - flow.left } else { Length::ZERO };
        let blocks = self.inside(&node.nodes, size, start.max(Length::ZERO), &inner)?;
        if blocks.is_empty() && node.child("isd").is_none() && !is_table {
            // Lines and boxes.
            self.lose(What::Object, How::Dropped);
        }
        Ok(blocks)
    }

    /// The text, the tables and the pictures among the sections of a frame.
    pub(crate) fn inside(
        &mut self,
        nodes: &'a [Node<'a>],
        size: [i64; 2],
        left: Length,
        flow: &Flow,
    ) -> Result<Vec<Block>, Error> {
        let mut blocks = Vec::new();
        for node in nodes {
            match (node.name, node.text) {
                (b"txt", Some(mut text)) => {
                    let own = self.story(&mut text, &mut flow.inner())?;
                    if own.iter().any(|block| !matches!(block, Block::Paragraph(own) if own.is_empty())) {
                        blocks.extend(own);
                    }
                }
                (b"tbl", _) => blocks.extend(self.table(node, left, flow)?.map(Block::Table)),
                (b"isd", _) => {
                    let placed = self.picture(node, size)?;
                    blocks.extend(placed.map(|placed| {
                        let inlines = vec![Inline::new(InlineKind::Picture(placed))];
                        // In its frame it stands at the left.
                        let props = ParaProps { alignment: Some(Alignment::Left), ..ParaProps::default() };
                        Block::Paragraph(Paragraph { inlines, props, ..Paragraph::default() })
                    }));
                }
                _ => {}
            }
        }
        Ok(blocks)
    }

    /// A picture in a frame of this size, in twips.
    fn picture(&mut self, node: &Node<'a>, size: [i64; 2]) -> Result<Option<PlacedPicture>, Error> {
        // It is named after its number, as in ".X12".
        let number = node.words(0).strip_prefix(b".X").map_or(-1, number);
        let Some((picture, is_near)) = self.stored(number)? else {
            self.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        if is_near {
            self.lose(What::Picture, How::Approximated);
        }
        // Its height is stored as what is missing to 65,536.
        let shown = [
            node.number(7),
            node.number(8).checked_sub(65_536).map_or(0, |n| if n < -65_535 { 0 } else { -n }),
        ];
        let shown = shown.map(|n| if (1..=65_535).contains(&n) { n } else { 0 });
        let mut placed = PlacedPicture::new(picture);
        let mut cut = [Length::ZERO; 2];
        let mut sides = [None; 2];
        for (at, side) in sides.iter_mut().enumerate() {
            let own = if shown[at] > 0 { shown[at] } else { size[at] };
            if own <= 0 {
                continue;
            }
            // The frame shows no more than there is room for. A little is only how it was rounded.
            let seen = if size[at] > 0 && own > size[at] + 40 { size[at] } else { own };
            cut[at] = Length::twips(own - seen);
            *side = Some(Length::twips(seen));
        }
        if let [Some(width), Some(height)] = sides {
            (placed.width, placed.height) = (Some(width), Some(height));
            placed.crop = Sides { right: cut[0], bottom: cut[1], ..Sides::default() };
        }
        if node.number(10) != 0 {
            // It is turned.
            self.lose(What::Picture, How::Approximated);
        }
        Ok(Some(placed))
    }

    /// The picture with this number, if it is of a kind that documents have, and whether it is only how that
    /// looked.
    fn stored(&mut self, number: i64) -> Result<Option<(PictureId, bool)>, Error> {
        let Some(&at) = self.objects.get(&number) else { return Ok(None) };
        if let Some(known) = self.pictures.get(&at) {
            return Ok(*known);
        }
        let object = &self.parts.objects[at];
        let mut found = object.data.and_then(kind);
        let mut is_near = false;
        if let (None, Some(bitmap)) = (&found, object.snapshot.and_then(snapshot)) {
            // How it looked is better than nothing.
            self.budget.memory(bitmap.dib_len())?;
            self.budget.work(bitmap.dib_len())?;
            found = Some((PictureKind::Dib, bitmap.to_dib().into()));
            is_near = true;
        }
        let id = match found {
            Some((kind, data)) => {
                self.budget.memory(2 * data.len() + size_of::<Picture>())?;
                self.document.pictures.push(Picture { kind, data: data.into() });
                Some((PictureId(self.document.pictures.len() as u32 - 1), is_near))
            }
            None => None,
        };
        self.pictures.insert(at, id);
        Ok(id)
    }

    /// Says which frames no text has named after all.
    pub(crate) fn unread(&mut self) {
        for at in 0..self.frames.all.len() {
            if !self.frames.all[at].is_read {
                let what = self.what(at);
                self.lose(what, How::Dropped);
            }
        }
    }
}

/// What a picture is by its first bytes, and those of its bytes that are the picture. The program's own drawings, and what is written
/// for a printer, no document has.
fn kind(data: &[u8]) -> Option<(PictureKind, Cow<'_, [u8]>)> {
    const PLACEABLE: &[u8] = &[0xd7, 0xcd, 0xc6, 0x9a];
    const PLACEABLE_HEADER: usize = 22;
    const FILE_HEADER: usize = 14;
    let as_it_is = |kind| Some((kind, Cow::Borrowed(data)));
    match data {
        [b'B', b'M', ..] => Some((PictureKind::Dib, data.get(FILE_HEADER..)?.into())),
        [b'G', b'I', b'F', b'8', ..] => as_it_is(PictureKind::Gif),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => as_it_is(PictureKind::Tiff),
        [0xff, 0xd8, 0xff, ..] => as_it_is(PictureKind::Jpeg),
        [0xff, b'W', b'P', b'C', ..] => as_it_is(PictureKind::Wpg),
        [1 | 2, 0, 9, 0, 0, 1 | 3, ..] => as_it_is(PictureKind::Wmf),
        _ if data.starts_with(PLACEABLE) => {
            Some((PictureKind::Wmf, data.get(PLACEABLE_HEADER..).filter(|data| !data.is_empty())?.into()))
        }
        _ => {
            let shown = ole1::object(data)?.shown?;
            match shown.kind {
                // Its data starts with how it is measured.
                b"METAFILEPICT" => Some((PictureKind::Wmf, shown.data.get(8..)?.into())),
                b"DIB" => Some((PictureKind::Dib, shown.data.into())),
                _ => None,
            }
        }
    }
}

/// How a picture looked on the screen: two letters, its size and what its dots are, how many there are to an inch, and the dots.
fn snapshot(data: &[u8]) -> Option<Bitmap<'_>> {
    const HEAD: usize = 18;
    let (head, dots) = data.strip_prefix(b"SS").and_then(|_| data.split_at_checked(HEAD))?;
    let mut as_in_windows = [0; 14];
    as_in_windows[2..8].copy_from_slice(&head[2..8]);
    (as_in_windows[8], as_in_windows[9]) = (head[9], head[8]);
    let bitmap = Bitmap::of(&as_in_windows, dots)?;
    let needs = usize::from(bitmap.row) * usize::from(bitmap.height) * usize::from(bitmap.planes);
    // Some are only a dot or two, where there was nothing to see.
    (needs <= dots.len() && bitmap.width > 2 && bitmap.height > 2).then_some(bitmap)
}
