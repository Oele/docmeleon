//! Tables, pictures, equations and shapes of version 5: all of them stand in the text as one letter.

use docmeleon_core::{Color, Error, How, Length, What};
use docmeleon_packing::zip::inflate;
use docmeleon_text::{
    Alignment, Block, Cell, InlineKind, PictureId, PlacedPicture, Sides, Table, VerticalAlign,
};

use super::looks::{border, color, ground, units};
use super::read::{Reading, Where};
use super::{Node, tag, text};
use crate::bytes::{byte, int, long, short, word};
use crate::flow::{Flow, Piece};
use crate::grid::{self, Placed};
use crate::kit::{Frame, Stand};
use crate::looks::LookId;

/// How many units a dot of a picture is wide where the files say what is cut off.
const DOT: i64 = 75;
/// What is cut off is only told if it is more than this many units: the files round it.
const NEAR: i64 = 100;
/// Pictures are packed or not, whatever holds for the rest of the file.
const WAY: u16 = 3 << 4;
const NEVER_PACKED: u16 = 2 << 4;

/// A picture that the document has, and how many dots it is wide and high.
#[derive(Clone, Copy, Debug)]
pub(super) struct Taken {
    id: PictureId,
    dots: Option<[u32; 2]>,
}

/// Room around text, on four sides.
fn sides(data: &[u8], at: usize) -> Sides<Length> {
    let side = |n: usize| units(short(data, at + 2 * n));
    Sides { left: side(0), right: side(1), top: side(2), bottom: side(3) }
}

/// Where text stands in a cell or a box.
fn align(list: &[u8]) -> VerticalAlign {
    match long(list, 4) >> 5 & 3 {
        1 => VerticalAlign::Middle,
        2 => VerticalAlign::Bottom,
        _ => VerticalAlign::Top,
    }
}

/// Where an object stands: as a letter where its paragraph is, or somewhere on the page.
fn stand(object: &[u8]) -> Stand {
    let flags = long(object, 4);
    let alignment = match flags >> 10 & 7 {
        _ if flags & 1 != 0 => Alignment::Left,
        1 => Alignment::Center,
        2 | 4 => Alignment::Right,
        _ => Alignment::Left,
    };
    let is_left = flags & 1 == 0 && alignment == Alignment::Left;
    // Where the edge is of what it is measured from is only known if that is the text.
    let is_from_text = matches!(flags >> 8 & 3, 2 | 3);
    let left = if is_left && is_from_text { units(int(object, 12)).max(Length::ZERO) } else { Length::ZERO };
    Stand { alignment, left }
}

impl Reading<'_> {
    /// An object with the text that belongs to it, which comes before or behind it.
    pub(super) fn with_caption(
        &mut self,
        control: Node<'_, '_>,
        flow: &mut Flow,
        mut object: impl FnMut(&mut Self, &mut Flow) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let is_caption = |node: &Node<'_, '_>| matches!(node.kind(), tag::LIST | tag::PARAGRAPH);
        let Some(first) = control.inner().next().filter(is_caption) else { return object(self, flow) };
        let side = long(first.data(), 8) & 3;
        // Beside the object: that is where a document cannot have it.
        self.kit.lose_unless(side >= 2, What::Object, How::Approximated);
        if side != 2 {
            object(self, flow)?;
        }
        let blocks = self.list(control.inner().take_while(is_caption), Where::Inside)?;
        flow.piece(Piece::Blocks(blocks), &mut self.kit.budget)?;
        if side == 2 {
            object(self, flow)?;
        }
        Ok(())
    }

    pub(super) fn table(
        &mut self,
        control: Node<'_, '_>,
        para: Alignment,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let Some(table) = control.first(tag::TABLE).map(Node::data) else {
            // Its text is there also if the table is not.
            self.kit.lose(What::Damage, How::Dropped);
            let blocks = self.list(control.inner(), Where::Inside)?;
            return flow.piece(Piece::Blocks(blocks), &mut self.kit.budget);
        };
        let mut stand = stand(control.data());
        if long(control.data(), 4) & 1 != 0 && matches!(para, Alignment::Center | Alignment::Right) {
            stand.alignment = para;
        }
        let repeats = long(table, 0) & 4 != 0;
        let padding = sides(table, 10);
        let zones = 18 + 2 * usize::from(word(table, 4));
        let behind = self.info.fill(word(table, zones)).map(|fill| fill.color).unwrap_or_default();
        let count = word(table, zones + 2).into();
        let zones: Vec<&[u8; 10]> =
            table.get(zones + 4..).unwrap_or_default().as_chunks().0.iter().take(count).collect();
        // Cells do not touch each other.
        self.kit.lose_unless(word(table, 8) == 0, What::Table, How::Approximated);
        self.with_caption(control, flow, |this, flow| {
            let mut cells = Vec::new();
            let mut nodes = control.inner().skip_while(|node| node.kind() != tag::TABLE).skip(1).peekable();
            while let Some(node) = nodes.next() {
                if node.kind() != tag::LIST {
                    this.kit.lose(What::Unknown, How::Dropped);
                    continue;
                }
                this.kit.budget.memory(2 * size_of::<Placed>())?;
                this.kit.budget.work(zones.len())?;
                let data = node.data();
                let text = std::iter::from_fn(|| nodes.next_if(|node| node.kind() == tag::PARAGRAPH));
                let blocks = this.list(text, Where::Inside)?;
                let flags = long(data, 4);
                let (column, row) = (word(data, 8), word(data, 10));
                let fill = this.info.fill(word(data, 32)).cloned().unwrap_or_default();
                let mut has_more = fill.has_more;
                let mut color = if fill.color == Color::Auto { behind } else { fill.color };
                for &zone in &zones {
                    let [top, left, bottom, right] = [0, 2, 4, 6].map(|at| word(zone, at));
                    let is_in = (top..=bottom).contains(&row) && (left..=right).contains(&column);
                    if let Some(zone) = this.info.fill(word(zone, 8)).filter(|_| is_in) {
                        has_more |= zone.has_more;
                        if fill.color == Color::Auto && zone.color != Color::Auto {
                            color = zone.color;
                        }
                    }
                }
                // Lines from corner to corner, patterns, and text from above to below.
                this.kit.lose_unless(!has_more && flags & 7 == 0, What::Table, How::Approximated);
                let end = |from: u16, count: u16| u32::from(from) + u32::from(count.max(1));
                cells.push(Placed {
                    columns: [column.into(), end(column, word(data, 12))],
                    rows: [row.into(), end(row, word(data, 14))],
                    width: units(int(data, 16)).max(Length::ZERO),
                    height: units(int(data, 20)).max(Length::ZERO),
                    padding: (flags & 1 << 16 != 0).then(|| sides(data, 24)),
                    is_heading: repeats && flags & 1 << 18 != 0,
                    cell: Cell {
                        borders: fill.sides,
                        fill: color,
                        align: align(data),
                        blocks,
                        ..Cell::default()
                    },
                });
            }
            let made = grid::rows(cells, padding, &mut this.kit.budget)?;
            this.kit.lose_unless(made.is_same, What::Table, How::Approximated);
            let mut rows = made.rows;
            for row in &mut rows {
                (row.alignment, row.left) = (stand.alignment, stand.left);
            }
            if rows.is_empty() {
                return Ok(());
            }
            flow.piece(Piece::Blocks(vec![Block::Table(Table { rows })]), &mut this.kit.budget)
        })
    }

    /// A picture, a shape, or several of them.
    pub(super) fn object(
        &mut self,
        control: Node<'_, '_>,
        look: LookId,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.with_caption(control, flow, |this, flow| {
            let mut is_there = false;
            for shape in control.inner().filter(|node| node.kind() == tag::SHAPE) {
                is_there = true;
                this.shape(shape, Some(control.data()), look, flow)?;
            }
            this.kit.lose_unless(is_there, What::Object, How::Dropped);
            Ok(())
        })
    }

    /// A shape. The outermost one has what the object says of its place and size.
    fn shape(
        &mut self,
        shape: Node<'_, '_>,
        object: Option<&[u8]>,
        look: LookId,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let data = shape.data();
        // The outermost one says twice what it is.
        let head = data.get(if long(data, 0) == long(data, 4) { 8 } else { 4 }..).unwrap_or_default();
        let size = match object {
            Some(object) => [units(int(object, 16)), units(int(object, 20))],
            None => [units(int(head, 20)), units(int(head, 24))],
        };
        let is_turned = long(head, 28) & 3 != 0 || word(head, 32) != 0;
        match &shape.name() {
            b"$pic" => {
                let Some(picture) = shape.first(tag::PICTURE).map(Node::data) else {
                    self.kit.lose(What::Picture, How::Dropped);
                    return Ok(());
                };
                let is_as_letter = object.is_some_and(|object| long(object, 4) & 1 != 0);
                // Turned, or lighter, darker or without its colours.
                let is_plain = !is_turned && picture.iter().skip(68).take(3).all(|&byte| byte == 0);
                let words = object.map(|object| text(object, 44).0).filter(|words| !words.trim().is_empty());
                self.kit.budget.memory(words.as_ref().map_or(0, String::len))?;
                if let Some(placed) = self.placed(picture, size)? {
                    self.kit.lose_unless(is_as_letter && is_plain, What::Picture, How::Approximated);
                    let kind =
                        InlineKind::Picture(PlacedPicture { description: words.map(Into::into), ..placed });
                    flow.add(kind, look, &mut self.kit.budget)?;
                }
                Ok(())
            }
            b"$con" => {
                self.depth += 1;
                self.kit.budget.depth(self.depth)?;
                // Where they stand to each other.
                self.kit.lose(What::Object, How::Approximated);
                for shape in shape.inner().filter(|node| node.kind() == tag::SHAPE) {
                    self.shape(shape, None, look, flow)?;
                }
                self.depth -= 1;
                Ok(())
            }
            _ => {
                let turns = usize::from(word(head, 42));
                let tail = head.get(44 + 48 * (1 + 2 * turns)..).unwrap_or_default();
                let (fill, has_more) = ground(tail.get(13..).unwrap_or_default());
                let kinds = long(tail, 13);
                self.kit.lose_unless(kinds & 2 == 0, What::Picture, How::Dropped);
                let Some(list) = shape.first(tag::LIST).map(Node::data) else {
                    // A shape without text, or an object of another program.
                    self.kit.lose(What::Object, How::Dropped);
                    return Ok(());
                };
                let blocks = self.list(shape.inner(), Where::Inside)?;
                let line = border((long(tail, 8) & 63) as u8, units(int(tail, 4)), color(tail, 0));
                let borders = Sides { left: line, right: line, top: line, bottom: line };
                let [width, height] = size;
                self.kit.lose(What::Object, How::Approximated);
                self.kit.lose_unless(!has_more, What::Object, How::Approximated);
                let frame = Frame { width, height, borders, fill, padding: sides(list, 8) };
                let blocks = self.kit.boxed(blocks, frame, object.map(stand).unwrap_or_default())?;
                flow.piece(Piece::Blocks(blocks), &mut self.kit.budget)
            }
        }
    }

    /// A picture at its place, with what is cut off of it.
    fn placed(&mut self, data: &[u8], size: [Length; 2]) -> Result<Option<PlacedPicture>, Error> {
        let Some(Taken { id, dots }) = self.picture_of(word(data, 71))? else { return Ok(None) };
        let [left, top, right, bottom] = [44, 48, 52, 56].map(|at| i64::from(int(data, at)));
        // How large all of it is, in the same units.
        let whole = match dots {
            Some(dots) => dots.map(|dots| i64::from(dots) * DOT),
            None if data.len() >= 90 => [int(data, 82).into(), int(data, 86).into()],
            None => [right, bottom],
        };
        let cut = |size: Length, before: i64, after: i64, whole: i64| {
            let shown = after - before;
            let is_near = before.abs() <= NEAR && (whole - after).abs() <= NEAR;
            if is_near || shown <= 0 || whole <= 0 || before < 0 || after > whole + NEAR {
                return [Length::ZERO; 2];
            }
            [before, (whole - after).max(0)].map(|cut| size.scaled(cut, shown))
        };
        let [width, height] = size;
        let [from_left, from_right] = cut(width, left, right, whole[0]);
        let [from_top, from_bottom] = cut(height, top, bottom, whole[1]);
        let shown = |size: Length| Some(size).filter(|size| *size > Length::ZERO);
        Ok(Some(PlacedPicture {
            width: shown(width),
            height: shown(height),
            crop: Sides { left: from_left, right: from_right, top: from_top, bottom: from_bottom },
            ..PlacedPicture::new(id)
        }))
    }

    /// The picture with a number, counted from 1.
    fn picture_of(&mut self, number: u16) -> Result<Option<Taken>, Error> {
        if let Some(&taken) = self.taken.get(&number) {
            self.kit.lose_unless(taken.is_some(), What::Picture, How::Dropped);
            return Ok(taken);
        }
        let taken = self.take(number)?;
        self.taken.insert(number, taken);
        Ok(taken)
    }

    fn take(&mut self, number: u16) -> Result<Option<Taken>, Error> {
        let place = usize::from(number).checked_sub(1);
        let Some(&item) = place.and_then(|at| self.info.files.get(at)) else {
            self.kit.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        let flags = word(item, 0);
        let (ending, _) = text(item, 4);
        let name = format!("BinData/BIN{:04X}.{ending}", word(item, 2));
        // The first kind is a picture in a file of its own.
        let stream = if flags & 15 == 0 { None } else { self.ole.stream(&name, &mut self.kit.budget)? };
        let Some(stream) = stream else {
            self.kit.lose(What::Picture, How::Dropped);
            return Ok(None);
        };
        let is_packed = match flags & WAY {
            0 => self.is_packed,
            way => way != NEVER_PACKED,
        };
        let (data, is_whole) = match is_packed {
            true => inflate(&stream.data, &mut self.kit.budget)?,
            false => (stream.data.into_owned(), true),
        };
        self.kit.lose_unless(is_whole && stream.is_whole, What::Damage, How::Dropped);
        let dots = dots(&data);
        Ok(self.kit.picture(&data, &name)?.map(|id| Taken { id, dots }))
    }

    /// An equation: the text that it was typed as.
    pub(super) fn equation(
        &mut self,
        control: Node<'_, '_>,
        look: LookId,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.with_caption(control, flow, |this, flow| {
            let script = control.first(tag::EQUATION).map(|node| text(node.data(), 4).0).unwrap_or_default();
            let script = script.replace("\r\n", " ").replace(['\r', '\n'], " ");
            let is_there = !script.is_empty();
            this.kit.lose(What::Object, if is_there { How::Approximated } else { How::Dropped });
            flow.text(&script, look, &mut this.kit.budget)
        })
    }
}

/// How many dots a picture is wide and high, of the kinds that the program puts in its files.
fn dots(data: &[u8]) -> Option<[u32; 2]> {
    let two = |at: usize| Some(u32::from(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?)));
    let four = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let dots = match data {
        [0x89, b'P', b'N', b'G', ..] => [four(16)?, four(20)?],
        [b'G', b'I', b'F', ..] => [word(data, 6).into(), word(data, 8).into()],
        [b'B', b'M', ..] => [int(data, 18).unsigned_abs(), int(data, 22).unsigned_abs()],
        [0xff, 0xd8, ..] => {
            // Its parts have their length before them, up to the one that has the size.
            let mut at = 2;
            loop {
                let kind = byte(data, at + 1);
                match (*data.get(at)?, kind) {
                    (0xff, 0xff) => at += 1,
                    (0xff, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) => {
                        break [two(at + 7)?, two(at + 5)?];
                    }
                    (0xff, 0xda) => return None,
                    (0xff, _) => at += 2 + two(at + 2)?.max(2) as usize,
                    _ => return None,
                }
            }
        }
        _ => return None,
    };
    Some(dots).filter(|dots| dots.iter().all(|&count| count > 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_of_pictures() {
        assert_eq!(dots(b"GIF89a\x05\0\x07\0"), Some([5, 7]));
        assert_eq!(dots(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0\0\0\0\x09"), Some([256, 9]));
        let mut bitmap = b"BM".to_vec();
        bitmap.resize(18, 0);
        bitmap.extend([3, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff]);
        assert_eq!(dots(&bitmap), Some([3, 2]));
        let photo = b"\xff\xd8\xff\xe0\0\x04ab\xff\xff\xc0\0\x0b\x08\0\x10\0\x20\x01";
        assert_eq!(dots(photo), Some([32, 16]));
        assert_eq!(dots(&photo[..12]), None);
        assert_eq!(dots(b"\xff\xd8\xff\xe0\0\0\xff\xe0\0\0"), None);
        assert_eq!(dots(b"II*\0"), None);
    }
}
