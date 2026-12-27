//! Pictures ([MS-DOC] 2.9.190 to 2.9.193) and drawings ([MS-ODRAW] 2.2).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use docmeleon_core::{Budget, Error, Length, Limit};
use docmeleon_text::{Picture, PictureId, PictureKind, PlacedPicture, Sides};
use miniz_oxide::inflate::{TINFLStatus, decompress_to_vec_zlib_with_limit};

use crate::bytes::{long, part, short, wide, word};
use crate::fib::table;
use crate::records::Records;

/// Of a picture, as what is cut off is counted.
const WHOLE: i64 = 65_536;
/// No picture is larger than this on paper.
const LARGEST: Length = Length::points(14_400);
/// Of the size of a whole group, as what is in it is counted.
const GROUP: i64 = 1 << 20;

const GROUPS: u16 = 0xf003;
const SHAPE: u16 = 0xf004;
const STORE: u16 = 0xf007;

/// A record of a drawing: what comes before it, what it is, and what is in it.
struct Record<'d> {
    head: u16,
    kind: u16,
    /// Where what is in it starts in the bytes that the record is in.
    at: usize,
    data: &'d [u8],
}

impl Record<'_> {
    /// Whether there are records in it.
    fn is_container(&self) -> bool {
        self.head & 15 == 15
    }
}

/// The records after each other in a stretch of bytes.
fn records(bytes: &[u8]) -> impl Iterator<Item = Record<'_>> {
    let mut next = 0;
    std::iter::from_fn(move || {
        let head = bytes.get(next..)?;
        let (own, kind, len) = (word(head, 0)?, word(head, 2)?, long(head, 4)? as usize);
        let (at, data) = (next + 8, part(head, 8, len));
        next = at + data.len();
        Some(Record { head: own, kind, at, data })
    })
}

/// What a shape says.
#[derive(Clone, Debug, Default)]
struct Shape {
    /// The number of the shape.
    id: u32,
    /// The number of its picture in the store, counted from 1.
    picture: usize,
    /// What is cut off at the top, right, bottom and left.
    crop: [i64; 4],
    is_turned: bool,
    description: Option<Arc<str>>,
    /// How large it is in its group, by [`GROUP`].
    share: [i64; 2],
}

/// Reads a shape.
fn shape(bytes: &[u8]) -> Shape {
    let mut shape = Shape { share: [GROUP; 2], ..Shape::default() };
    for record in records(bytes) {
        match record.kind {
            0xf00a => {
                shape.id = long(record.data, 0).unwrap_or(0);
                let flags = long(record.data, 4).unwrap_or(0);
                // It stands as in a mirror.
                shape.is_turned |= flags & 0xc0 != 0;
            }
            0xf00b | 0xf122 => {
                let count = usize::from(record.head >> 4);
                // What is long comes behind the list.
                let mut at = 6 * count;
                for k in 0..count {
                    let (Some(id), Some(value)) = (word(record.data, 6 * k), long(record.data, 6 * k + 2))
                    else {
                        break;
                    };
                    let long = part(record.data, at, value as usize);
                    if id & 0x8000 != 0 {
                        at = at.saturating_add(value as usize);
                    }
                    match id & 0x3fff {
                        0x0004 => shape.is_turned |= value != 0,
                        0x0100 => shape.crop[0] = i64::from(value as i32),
                        0x0101 => shape.crop[2] = i64::from(value as i32),
                        0x0102 => shape.crop[3] = i64::from(value as i32),
                        0x0103 => shape.crop[1] = i64::from(value as i32),
                        0x0104 if id & 0x8000 == 0 => shape.picture = value as usize,
                        0x0381 if id & 0x8000 != 0 => {
                            let text = wide(long, 0, 1000);
                            let text = text.split('\0').next().unwrap_or_default();
                            shape.description =
                                Some(text).filter(|text| !text.trim().is_empty()).map(Arc::from);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    shape
}

/// How far a group counts, and where what is in it stands: left, top, right and bottom.
fn sides(bytes: &[u8]) -> Option<[i64; 4]> {
    let of = |at| long(bytes, at).map(|n| i64::from(n as i32));
    Some([of(0)?, of(4)?, of(8)?, of(12)?])
}

/// A picture or a text box where it stands.
#[derive(Clone, Debug)]
pub(super) struct Placed {
    /// The number of the shape, by which its text is found.
    pub(super) id: u32,
    pub(super) picture: Option<PlacedPicture>,
    /// It has a picture, also if that cannot be read.
    pub(super) has_picture: bool,
    pub(super) is_turned: bool,
}

/// The pictures of a file that are in the document, and the drawings that text flows around.
#[derive(Debug, Default)]
pub(super) struct Pictures {
    known: HashMap<(PictureKind, Arc<[u8]>), PictureId>,
    /// Where the pictures of the store are: in the table stream, or in the main one.
    store: Vec<Option<(bool, usize)>>,
    /// The pictures of the store that have been read.
    read: HashMap<usize, Option<PictureId>>,
    /// The shapes that the text can name, with those in them.
    shapes: HashMap<u32, Vec<Shape>>,
}

impl Pictures {
    /// Reads the list of the pictures and the shapes of a file.
    pub(super) fn new(file: &Records, budget: &mut Budget) -> Result<Pictures, Error> {
        let mut pictures = Pictures::default();
        let bytes = file.table(table::DRAWINGS);
        budget.work(bytes.len())?;
        budget.memory(bytes.len())?;
        let start = file.fib.table(table::DRAWINGS).0;
        let Some(group) = records(bytes).next().filter(|first| first.kind == 0xf000) else {
            return Ok(pictures);
        };
        for store in records(group.data).filter(|record| record.kind == 0xf001) {
            for entry in records(store.data) {
                let place = if entry.kind == STORE {
                    let name = usize::from(entry.data.get(33).copied().unwrap_or(0));
                    let own = entry.data.get(36 + name..).filter(|own| own.len() > 8);
                    match (own, long(entry.data, 28)) {
                        // In the entry itself.
                        (Some(_), _) => Some((true, start + 8 + store.at + entry.at + 36 + name)),
                        (None, Some(at)) if at != u32::MAX => Some((false, at as usize)),
                        _ => None,
                    }
                } else {
                    None
                };
                pictures.store.push(place);
            }
        }
        // Behind that come the drawings of the text and of the headers, each with a byte before it.
        let mut rest = bytes.get(8 + group.data.len()..).unwrap_or_default();
        while let Some(drawing) = rest.get(1..).and_then(|rest| records(rest).next()) {
            rest = &rest[9 + drawing.data.len()..];
            for record in records(drawing.data) {
                match record.kind {
                    GROUPS => pictures.group(record.data, None, 0, budget)?,
                    SHAPE => pictures.put(None, shape(record.data)),
                    _ => {}
                }
            }
        }
        Ok(pictures)
    }

    fn put(&mut self, whole: Option<u32>, shape: Shape) {
        self.shapes.entry(whole.unwrap_or(shape.id)).or_default().push(shape);
    }

    /// Reads a group of shapes. The first says what the group is, and the outermost group is the whole drawing.
    fn group(
        &mut self,
        bytes: &[u8],
        around: Option<(Option<u32>, [i64; 2])>,
        depth: usize,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        budget.depth(depth)?;
        let mut own: Option<(Option<u32>, [i64; 2], [i64; 2])> = None;
        for record in records(bytes) {
            budget.memory(size_of::<Shape>())?;
            // How large something is in the group around it.
            let share = |of: [i64; 2], unit: [i64; 2]| {
                let mut all = records(record.data);
                let anchor = all.find(|record| record.kind == 0xf00f).and_then(|record| sides(record.data));
                let size = anchor.map(|[left, top, right, bottom]| [right - left, bottom - top]);
                [0, 1].map(|k| match size {
                    Some(size) if unit[k] > 0 => {
                        let part = i128::from(size[k].max(0)) * i128::from(of[k]) / i128::from(unit[k]);
                        part.min(i128::from(GROUP)) as i64
                    }
                    _ => of[k],
                })
            };
            match (record.kind, own) {
                (GROUPS, None) => {}
                (SHAPE, None) => {
                    let mut first = shape(record.data);
                    let mut all = records(record.data);
                    let system = all.find(|record| record.kind == 0xf009).and_then(|r| sides(r.data));
                    let unit =
                        system.map_or([0; 2], |[left, top, right, bottom]| [right - left, bottom - top]);
                    let id = first.id;
                    own = Some(match around {
                        // All drawings: what is in it is each by itself.
                        None => (None, [GROUP; 2], [0; 2]),
                        Some((whole, of)) => (Some(whole.unwrap_or(id)), of, unit),
                    });
                    if around.is_some() {
                        first.picture = 0;
                        self.put(own.and_then(|own| own.0), first);
                    }
                }
                (SHAPE, Some((whole, of, unit))) => {
                    let mut shape = shape(record.data);
                    if whole.is_some() {
                        shape.share = share(of, unit);
                    }
                    self.put(whole, shape);
                }
                (GROUPS, Some((whole, of, unit))) => {
                    // Its own first shape says how large it is.
                    let first = records(record.data).next();
                    let anchor = first.and_then(|first| {
                        records(first.data).find(|r| r.kind == 0xf00f).and_then(|r| sides(r.data))
                    });
                    let mut inner = of;
                    if let (Some([left, top, right, bottom]), true) = (anchor, whole.is_some()) {
                        let size = [right - left, bottom - top];
                        for k in [0, 1].into_iter().filter(|&k| unit[k] > 0) {
                            let part = i128::from(size[k].max(0)) * i128::from(of[k]) / i128::from(unit[k]);
                            inner[k] = part.min(i128::from(GROUP)) as i64;
                        }
                    }
                    self.group(record.data, Some((whole, inner)), depth + 1, budget)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The drawing that a place in the text names: each picture and text box in it.
    pub(super) fn drawing(
        &mut self,
        file: &Records,
        id: u32,
        size: [Length; 2],
        document: &mut Vec<Picture>,
        budget: &mut Budget,
    ) -> Result<Vec<Placed>, Error> {
        let shapes = self.shapes.get(&id).cloned().unwrap_or_default();
        let mut all = Vec::with_capacity(shapes.len());
        for shape in shapes {
            let mut picture = None;
            if let Some(at) = shape.picture.checked_sub(1) {
                let size = [0, 1].map(|k| size[k].scaled(shape.share[k], GROUP));
                let own = self.of_store(file, at, document, budget)?;
                picture = own.map(|own| place(own, size, &shape));
            }
            let has_picture = shape.picture > 0;
            all.push(Placed { id: shape.id, picture, has_picture, is_turned: shape.is_turned });
        }
        Ok(all)
    }

    fn of_store(
        &mut self,
        file: &Records,
        at: usize,
        document: &mut Vec<Picture>,
        budget: &mut Budget,
    ) -> Result<Option<PictureId>, Error> {
        if let Some(known) = self.read.get(&at) {
            return Ok(*known);
        }
        let place = self.store.get(at).copied().flatten();
        let bytes = place.map(|(is_in_table, at)| {
            let stream = if is_in_table { &file.table } else { &file.main };
            stream.get(at..).unwrap_or_default()
        });
        let picture = match bytes.and_then(|bytes| records(bytes).next()) {
            Some(record) => self.blip(&record, document, budget)?,
            None => None,
        };
        self.read.insert(at, picture);
        Ok(picture)
    }

    /// The picture that stands in the text like a letter, by its place in the stream with the data.
    pub(super) fn in_line(
        &mut self,
        file: &Records,
        at: usize,
        document: &mut Vec<Picture>,
        budget: &mut Budget,
    ) -> Result<Option<Placed>, Error> {
        let data: &[u8] = &file.data;
        let len = long(data, at).unwrap_or(0) as usize;
        let bytes = part(data, at, len);
        let (Some(head), Some(kind)) = (word(bytes, 4), word(bytes, 6)) else { return Ok(None) };
        let mut from = usize::from(head);
        // Word 97 says here too what is cut off at the left, at the top, at the right and at the bottom, and then the scale is
        // of what is left. In later versions this is nothing, and the scale is of all of it.
        let cut = [36, 38, 40, 42].map(|at| i64::from(short(bytes, at).unwrap_or(0)));
        let measure = |goal: usize, by: usize, cut: i64| {
            let of = i64::from(word(bytes, goal)?);
            let of = if cut < of { of - cut } else { of };
            let parts = i64::from(word(bytes, by)?);
            let parts = if parts == 0 { 1000 } else { parts };
            Some(Length::twips(of).scaled(parts, 1000)).filter(|length| *length > Length::ZERO)
        };
        let size = [measure(28, 32, cut[0] + cut[2]), measure(30, 34, cut[1] + cut[3])];
        let all = [28, 30].map(|at| i64::from(word(bytes, at).unwrap_or(0)).max(1));
        let old = Shape {
            crop: [
                cut[1] * WHOLE / all[1],
                cut[2] * WHOLE / all[0],
                cut[3] * WHOLE / all[1],
                cut[0] * WHOLE / all[0],
            ],
            ..Shape::default()
        };
        // One with the name of its file before it.
        if kind == 0x66 {
            from += 1 + usize::from(bytes.get(from).copied().unwrap_or(0));
        }
        let rest = bytes.get(from..).unwrap_or_default();
        if !matches!(kind, 0x64 | 0x66) {
            // Older ones have a metafile just so.
            let known = picture_of(rest).map(|(kind, from)| (kind, &rest[from..]));
            let Some((kind, own)) = known else { return Ok(None) };
            let id = self.keep(kind, own, document, budget)?;
            let picture = Some(place_of(id, size, &old));
            return Ok(Some(Placed { id: 0, picture, has_picture: true, is_turned: false }));
        }
        let (mut own, mut id) = (Shape::default(), None);
        let mut has_picture = false;
        budget.work(64)?;
        for record in records(rest) {
            match record.kind {
                SHAPE => own = shape(record.data),
                STORE => {
                    has_picture = true;
                    let name = usize::from(record.data.get(33).copied().unwrap_or(0));
                    let blip = record.data.get(36 + name..).and_then(|bytes| records(bytes).next());
                    if let (None, Some(blip)) = (id, blip) {
                        id = self.blip(&blip, document, budget)?;
                    }
                }
                0xf018..=0xf117 => {
                    has_picture = true;
                    if id.is_none() {
                        id = self.blip(&record, document, budget)?;
                    }
                }
                _ => {}
            }
        }
        if own.crop == [0; 4] {
            own.crop = old.crop;
        }
        let picture = id.map(|id| place_of(id, size, &own));
        Ok(Some(Placed { id: own.id, picture, has_picture, is_turned: own.is_turned }))
    }

    /// Reads the record of a picture.
    fn blip(
        &mut self,
        record: &Record,
        document: &mut Vec<Picture>,
        budget: &mut Budget,
    ) -> Result<Option<PictureId>, Error> {
        if record.is_container() {
            return Ok(None);
        }
        // One or two numbers of 16 bytes come first.
        let from = if record.head >> 4 & 1 != 0 { 32 } else { 16 };
        let rest = record.data.get(from..).unwrap_or_default();
        let is_metafile = matches!(record.kind, 0xf01a..=0xf01c);
        let data: Cow<[u8]> = if is_metafile {
            let packed = part(rest, 34, long(rest, 28).unwrap_or(0) as usize);
            if rest.get(32) == Some(&0) { Cow::Owned(unpack(packed, budget)?) } else { Cow::Borrowed(packed) }
        } else {
            Cow::Borrowed(rest.get(1..).unwrap_or_default())
        };
        let known = match record.kind {
            0xf01a => Some((PictureKind::Emf, 0)),
            0xf01b => Some((PictureKind::Wmf, 0)),
            0xf01c => Some((PictureKind::Pict, 0)),
            0xf01d | 0xf02a => Some((PictureKind::Jpeg, 0)),
            0xf01e => Some((PictureKind::Png, 0)),
            0xf01f => Some((PictureKind::Dib, 0)),
            0xf029 => Some((PictureKind::Tiff, 0)),
            _ => None,
        };
        // What the bytes say counts, for some programs put others in than they say.
        let Some((kind, from)) = picture_of(&data).or(known).filter(|_| !data.is_empty()) else {
            return Ok(None);
        };
        self.keep(kind, &data[from..], document, budget).map(Some)
    }

    /// Takes a picture into the document, once.
    fn keep(
        &mut self,
        kind: PictureKind,
        data: &[u8],
        document: &mut Vec<Picture>,
        budget: &mut Budget,
    ) -> Result<PictureId, Error> {
        budget.memory(data.len() + size_of::<Picture>())?;
        budget.work(data.len())?;
        let data: Arc<[u8]> = data.into();
        let new = PictureId(document.len() as u32);
        let id = *self.known.entry((kind, data.clone())).or_insert(new);
        if id == new {
            document.push(Picture { kind, data });
        }
        Ok(id)
    }
}

fn unpack(packed: &[u8], budget: &mut Budget) -> Result<Vec<u8>, Error> {
    let data = match decompress_to_vec_zlib_with_limit(packed, budget.memory_left()) {
        Ok(data) => data,
        Err(error) if error.status == TINFLStatus::HasMoreOutput => return Err(Error::Limit(Limit::Memory)),
        // As much of it as there is.
        Err(error) => error.output,
    };
    budget.memory(data.len())?;
    budget.work(data.len())?;
    Ok(data)
}

fn place(id: PictureId, size: [Length; 2], shape: &Shape) -> PlacedPicture {
    place_of(id, size.map(|side| Some(side).filter(|side| *side > Length::ZERO)), shape)
}

fn place_of(id: PictureId, size: [Option<Length>; 2], shape: &Shape) -> PlacedPicture {
    let [width, height] = size.map(|side| side.map(|side| side.min(LARGEST)));
    let [top, right, bottom, left] = shape.crop;
    // What is cut off is a part of all of it, and of that the size here is what is left.
    let cut = |shown: Option<Length>, ends: [i64; 2]| {
        let rest = WHOLE - ends[0] - ends[1];
        let is_some = rest > WHOLE / 1000 && ends.iter().all(|end| end.abs() < 100 * WHOLE);
        ends.map(|end| match shown {
            Some(shown) if is_some => shown.scaled(end, rest),
            _ => Length::ZERO,
        })
    };
    let ([left, right], [top, bottom]) = (cut(width, [left, right]), cut(height, [top, bottom]));
    PlacedPicture {
        width,
        height,
        crop: Sides { top, right, bottom, left },
        description: shape.description.clone(),
        ..PlacedPicture::new(id)
    }
}

/// What kind of picture bytes are, and where it starts as the model has it.
fn picture_of(data: &[u8]) -> Option<(PictureKind, usize)> {
    let at = |at: usize, bytes: &[u8]| data.get(at..).is_some_and(|rest| rest.starts_with(bytes));
    let begins = |bytes: &[u8]| data.starts_with(bytes);
    let is_pict = |from: usize| at(from + 10, &[0, 0x11, 2, 0xff]) || at(from + 10, &[0x11, 1]);
    Some(match () {
        () if begins(b"\x89PNG") => (PictureKind::Png, 0),
        () if begins(&[0xff, 0xd8, 0xff]) => (PictureKind::Jpeg, 0),
        () if begins(b"GIF8") => (PictureKind::Gif, 0),
        () if begins(b"II*\0") || begins(b"MM\0*") => (PictureKind::Tiff, 0),
        () if begins(b"BM") && data.len() > 14 + 12 => (PictureKind::Dib, 14),
        () if begins(&[1, 0, 0, 0]) && at(40, b" EMF") => (PictureKind::Emf, 0),
        () if begins(&[0xd7, 0xcd, 0xc6, 0x9a]) && data.len() > 22 => (PictureKind::Wmf, 22),
        () if begins(&[1, 0, 9, 0]) || begins(&[2, 0, 9, 0]) => (PictureKind::Wmf, 0),
        () if is_pict(512) => (PictureKind::Pict, 512),
        () if is_pict(0) => (PictureKind::Pict, 0),
        () => return None,
    })
}
