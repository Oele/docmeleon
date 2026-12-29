//! QuickDraw's pictures (Apple, Inside Macintosh: Imaging With QuickDraw, appendix A; the images of QuickTime: Inside Macintosh:
//! QuickTime). A picture is a list of operations, with codes of one byte in version 1 and of two in version 2. All its numbers have
//! their first byte first, and its unit is a point.

mod bits;
mod text;

use std::rc::Rc;

use docmeleon_core::{Error, How};

use crate::bytes::Bytes;
use crate::draw::{Clip, Drawing, Paint, Stroke};
use crate::image::{BLACK, Dot, WHITE};
use crate::shape::{Matrix, Path, Point, Rect, outline};

/// A pattern of eight by eight dots, or what a coloured one is.
#[derive(Clone, Debug)]
enum Pattern {
    Bits([u8; 8]),
    Color(Dot),
    Image(Rc<crate::image::Image>),
}

const SOLID: Pattern = Pattern::Bits([0xff; 8]);
const EMPTY: Pattern = Pattern::Bits([0; 8]);

/// What to do with a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verb {
    Frame,
    Paint,
    Erase,
    Invert,
    Fill,
}

impl Verb {
    fn of(code: u16) -> Option<Verb> {
        [Verb::Frame, Verb::Paint, Verb::Erase, Verb::Invert, Verb::Fill].get(usize::from(code & 7)).copied()
    }
}

/// What a pattern and a way of drawing come to.
enum Ink {
    Paint(Paint),
    Invert,
}

/// Whether the operation could be read to its end.
type Read = Result<Option<()>, Error>;

struct Reader<'d> {
    out: &'d mut Drawing,
    /// Whether it is of version 2, whose codes are words.
    is_wide: bool,
    /// How far everything is moved.
    origin: Point,
    clip: Option<Rc<Path>>,
    pen: Point,
    pen_size: [f64; 2],
    pen_mode: u16,
    pen_pattern: Pattern,
    fill_pattern: Pattern,
    back_pattern: Pattern,
    fore: Dot,
    back: Dot,
    /// Of the corners of rectangles.
    oval: [f64; 2],
    /// The last rectangle, round one, oval and arc, for operations that take the same again.
    rects: [Rect; 4],
    polygon: Rc<[Point]>,
    region: Rc<Path>,
    text: text::State,
    /// Where a photograph of QuickTime's was drawn just now.
    photograph: Option<Rect>,
}

/// Reads a picture.
pub(crate) fn read(data: &[u8], out: &mut Drawing) -> Result<(), Error> {
    let is_one = |start: usize| {
        let head = data.get(start..).unwrap_or_default();
        matches!(head.get(10..), Some([0x11, 1, ..] | [0, 0x11, 2, 0xff, ..]))
    };
    let start = [0, 512].into_iter().find(|&start| is_one(start)).ok_or(Error::NotThisFormat)?;
    let mut bytes = Bytes { data: &data[start..], at: 2 };
    let frame = rect(&mut bytes).filter(|frame| !frame.is_empty()).ok_or(Error::NotThisFormat)?;
    out.frame = frame;
    out.per_inch = Some([72.0; 2]);
    let is_wide = bytes.rest()[0] == 0;
    bytes.at += if is_wide { 4 } else { 2 };
    // Drawn for more than 72 dots to an inch: in a frame of its own, which fills the picture's.
    if is_wide && bytes.rest().starts_with(&[0x0c, 0, 0xff, 0xfe]) {
        let own = rect(&mut Bytes { at: bytes.at + 14, ..bytes }).filter(|own| !own.is_empty());
        if let Some(own) = own {
            out.frame = own;
            out.per_inch = Some([own.width() / frame.width() * 72.0, own.height() / frame.height() * 72.0]);
        }
    }
    let mut reader = Reader {
        out,
        is_wide,
        origin: [0.0; 2],
        clip: None,
        pen: [0.0; 2],
        pen_size: [1.0; 2],
        pen_mode: 8,
        pen_pattern: SOLID,
        fill_pattern: SOLID,
        back_pattern: EMPTY,
        fore: BLACK,
        back: WHITE,
        oval: [0.0; 2],
        rects: [Rect::default(); 4],
        polygon: Rc::default(),
        region: Rc::default(),
        text: text::State::default(),
        photograph: None,
    };
    loop {
        let code = if is_wide {
            bytes.at = bytes.at.next_multiple_of(2);
            bytes.big()
        } else {
            bytes.byte().map(u16::from)
        };
        reader.out.budget.work(1)?;
        match code {
            Some(0xff) => return Ok(()),
            Some(code) if reader.step(&mut bytes, code)?.is_some() => {}
            _ => {
                reader.out.damage();
                return Ok(());
            }
        }
    }
}

/// A point, which has its height first.
fn point(bytes: &mut Bytes<'_>) -> Option<Point> {
    let (y, x) = (bytes.big_signed()?, bytes.big_signed()?);
    Some([x.into(), y.into()])
}

/// A rectangle; one that is turned inside out is empty.
fn rect(bytes: &mut Bytes<'_>) -> Option<Rect> {
    let ([left, top], [right, bottom]) = (point(bytes)?, point(bytes)?);
    Some(Rect { left, top, right: right.max(left), bottom: bottom.max(top) })
}

fn color(bytes: &mut Bytes<'_>) -> Option<Dot> {
    let mut next = || bytes.big().map(|n| (n >> 8) as u8);
    Some([next()?, next()?, next()?, 255])
}

fn pattern(bytes: &mut Bytes<'_>) -> Option<[u8; 8]> {
    bytes.take(8)?.try_into().ok()
}

/// What has its length before it, that included.
fn sized<'a>(bytes: &mut Bytes<'a>) -> Option<Bytes<'a>> {
    let len = usize::from(bytes.big()?);
    bytes.take(len.checked_sub(2)?).map(Bytes::new)
}

/// A region: the rectangle around it and, if it is not that, where its rows begin and end.
fn region(bytes: &mut Bytes<'_>) -> Option<Path> {
    let mut bytes = sized(bytes)?;
    let around = rect(&mut bytes)?;
    if bytes.rest().is_empty() {
        return Some(Path::rect(around));
    }
    const END: i16 = 0x7fff;
    let mut rows = Vec::new();
    while let Some(y) = bytes.big_signed().filter(|&y| y != END) {
        let row = std::iter::from_fn(|| bytes.big_signed().filter(|&x| x != END));
        rows.push((i32::from(y), row.map(i32::from).collect()));
    }
    Some(outline(&rows).unwrap_or_else(|| Path::rect(around)))
}

/// A colour of the eight that QuickDraw had before Color QuickDraw, as Color QuickDraw shows them.
fn classic(n: u32) -> Dot {
    match n {
        30 => WHITE,
        69 => [252, 243, 5, 255],
        137 => [242, 8, 132, 255],
        205 => [221, 8, 6, 255],
        273 => [2, 171, 234, 255],
        341 => [0, 128, 17, 255],
        409 => [0, 0, 212, 255],
        _ => BLACK,
    }
}

impl Reader<'_> {
    /// Does an operation. None if the picture breaks off in it.
    fn step(&mut self, bytes: &mut Bytes<'_>, code: u16) -> Read {
        if !matches!(code, 0x90 | 0x98) {
            self.photograph = None;
        }
        if let 0x90 | 0x91 | 0x98..=0x9b = code {
            return self.bits(bytes, code);
        }
        if let 0x03..=0x06 | 0x0d | 0x10 | 0x16 | 0x28..=0x2d = code {
            return self.words(bytes, code);
        }
        if code == 0x8200 {
            return self.quicktime(bytes);
        }
        let Some(todo) = self.take(bytes, code) else { return Ok(None) };
        match todo {
            Todo::Nothing => {}
            Todo::Line(from, to) => self.line(from, to)?,
            Todo::Shape(verb, shape) => self.shape(verb, &shape)?,
            Todo::Lost => self.out.lose(How::Dropped),
        }
        Ok(Some(()))
    }

    /// Reads an operation that is no bitmap and no text.
    fn take(&mut self, bytes: &mut Bytes<'_>, code: u16) -> Option<Todo> {
        let is_same = code & 8 != 0;
        let verb = Verb::of(code);
        let shape = |shape: Shape| verb.map_or(Todo::Nothing, |verb| Todo::Shape(verb, shape));
        match code {
            0x01 => {
                self.clip = Some(Rc::new(region(bytes)?));
                self.clip_again();
            }
            0x02 => self.back_pattern = Pattern::Bits(pattern(bytes)?),
            0x07 => self.pen_size = point(bytes)?.map(|side| side.max(0.0)),
            0x08 => self.pen_mode = bytes.big()?,
            0x09 => self.pen_pattern = Pattern::Bits(pattern(bytes)?),
            0x0a => self.fill_pattern = Pattern::Bits(pattern(bytes)?),
            0x0b => self.oval = point(bytes)?.map(|side| side.max(0.0)),
            0x0c => {
                let (x, y) = (bytes.big_signed()?, bytes.big_signed()?);
                self.origin = [self.origin[0] - f64::from(x), self.origin[1] - f64::from(y)];
                self.clip_again();
            }
            0x0e => self.fore = classic(bytes.big_long()?),
            0x0f => self.back = classic(bytes.big_long()?),
            0x12..=0x14 => {
                let pattern = self.colored_pattern(bytes)?;
                match code {
                    0x12 => self.back_pattern = pattern,
                    0x13 => self.pen_pattern = pattern,
                    _ => self.fill_pattern = pattern,
                }
            }
            0x1a => self.fore = color(bytes)?,
            0x1b => self.back = color(bytes)?,
            0x20..=0x23 => {
                let from = if code & 1 == 0 { point(bytes)? } else { self.pen };
                let to = if code & 2 == 0 {
                    point(bytes)?
                } else {
                    let mut next = || bytes.byte().map(|n| f64::from(n.cast_signed()));
                    let (x, y) = (next()?, next()?);
                    [from[0] + x, from[1] + y]
                };
                self.pen = to;
                return Some(Todo::Line(from, to));
            }
            0x30..=0x6f => {
                let slot = usize::from((code >> 4) - 3);
                if !is_same {
                    self.rects[slot] = rect(bytes)?;
                }
                let rect = self.rects[slot];
                return Some(shape(match slot {
                    0 => Shape::Rect(rect),
                    1 => Shape::Round(rect),
                    2 => Shape::Oval(rect),
                    _ => {
                        let (start, sweep) = (bytes.big_signed()?, bytes.big_signed()?);
                        Shape::Arc(rect, start.into(), sweep.into())
                    }
                }));
            }
            0x70..=0x7f => {
                if !is_same {
                    let mut points = sized(bytes)?;
                    rect(&mut points)?;
                    self.polygon = std::iter::from_fn(|| point(&mut points)).collect();
                }
                return Some(shape(Shape::Polygon(self.polygon.clone())));
            }
            0x80..=0x8f => {
                if !is_same {
                    self.region = Rc::new(region(bytes)?);
                }
                return Some(shape(Shape::Region(self.region.clone())));
            }
            // An image of QuickTime's that is not compressed, the way of drawing of which is not described.
            0x8201 => {
                let len = bytes.big_long()?;
                bytes.take(len as usize)?;
                return Some(Todo::Lost);
            }
            // The version again.
            0x11 => bytes.take(if self.is_wide { 2 } else { 1 }).map(|_| ())?,
            _ => pass_over(bytes, code)?,
        }
        Some(Todo::Nothing)
    }

    /// The clip moves with everything else.
    fn clip_again(&mut self) {
        let mut clip = Clip::default();
        if let Some(path) = &self.clip {
            let [x, y] = self.origin;
            let moved = path.as_ref().clone().through(&Matrix::moving(x, y));
            match moved.bounds() {
                // Four corners and what closes them.
                Some(bounds) if moved.len() == 5 => clip.rect = Some(bounds),
                None => clip.rect = Some(Rect::default()),
                Some(bounds) => {
                    clip.rect = Some(bounds);
                    clip.paths.push(Rc::new(moved));
                }
            }
        }
        self.out.set_clip(clip);
    }

    fn moved(&self) -> Matrix {
        Matrix::moving(self.origin[0], self.origin[1])
    }

    /// What a pattern is when it is drawn in one of QuickDraw's ways. None if nothing is seen of it.
    fn ink(&mut self, pattern: &Pattern, mode: u16) -> Result<Option<Ink>, Error> {
        let (fore, back) = (Paint::Color(self.fore), Paint::Color(self.back));
        let mut bits = match pattern {
            Pattern::Bits(bits) => *bits,
            Pattern::Color(color) => return Ok(Some(Ink::Paint(Paint::Color(*color)))),
            Pattern::Image(image) => {
                let from = [self.out.frame.left, self.out.frame.top];
                return self.out.tiled(image, [1.0; 2], from).map(|paint| Some(Ink::Paint(paint)));
            }
        };
        // Those from 32 on count with colours. They are for screens with more of them.
        let mode = if mode >= 32 {
            self.out.lose(How::Approximated);
            0
        } else {
            mode & 7
        };
        if mode & 4 != 0 {
            bits = bits.map(|row| !row);
        }
        let [on, off] = match mode & 3 {
            0 => [fore, back],
            1 => [fore, Paint::None],
            2 if bits == [0xff; 8] => return Ok(Some(Ink::Invert)),
            2 => {
                if bits != [0; 8] {
                    self.out.lose(How::Approximated);
                }
                [Paint::Color(BLACK), Paint::None]
            }
            _ => [back, Paint::None],
        };
        let from = [self.out.frame.left, self.out.frame.top];
        let paint = self.out.dotted(&bits.map(|row| u16::from(row) << 8), [on, off], [1.0; 2], from)?;
        Ok((paint != Paint::None).then_some(Ink::Paint(paint)))
    }

    fn put(&mut self, path: Path, even: bool, ink: Option<Ink>) -> Result<(), Error> {
        let path = path.through(&self.moved());
        match ink {
            Some(Ink::Paint(paint)) => self.out.shape(&path, even, paint, None),
            Some(Ink::Invert) => self.out.invert(&path, even),
            None => Ok(()),
        }
    }

    fn pen_ink(&mut self) -> Result<Option<Ink>, Error> {
        let pattern = self.pen_pattern.clone();
        self.ink(&pattern, self.pen_mode)
    }

    /// What the pen touches on its way: it hangs below and to the right of its place.
    fn way(&self, from: Point, to: Point) -> Path {
        let [wide, high] = self.pen_size;
        let at = |[x, y]: Point, right: bool, below: bool| {
            [x + if right { wide } else { 0.0 }, y + if below { high } else { 0.0 }]
        };
        // From the left to the right, so that all ways turn the same way round.
        let (a, b) = if from[0] <= to[0] { (from, to) } else { (to, from) };
        if a[0] == b[0] || a[1] == b[1] {
            return Path::rect(
                Rect::of(at(a, false, false), at(b, true, true))
                    .with(Rect::of(at(b, false, false), at(a, true, true))),
            );
        }
        let corners = if a[1] < b[1] {
            [
                at(a, false, false),
                at(a, true, false),
                at(b, true, false),
                at(b, true, true),
                at(b, false, true),
                at(a, false, true),
            ]
        } else {
            [
                at(a, false, false),
                at(b, false, false),
                at(b, true, false),
                at(b, true, true),
                at(a, true, true),
                at(a, false, true),
            ]
        };
        Path::lines(corners, true)
    }

    fn line(&mut self, from: Point, to: Point) -> Result<(), Error> {
        if self.pen_size.contains(&0.0) {
            return Ok(());
        }
        let ink = self.pen_ink()?;
        self.put(self.way(from, to), false, ink)
    }

    fn shape(&mut self, verb: Verb, shape: &Shape) -> Result<(), Error> {
        let ink = match verb {
            // A pen of no size draws no lines, but fills.
            Verb::Frame if self.pen_size.contains(&0.0) => None,
            Verb::Frame | Verb::Paint => self.pen_ink()?,
            Verb::Invert => Some(Ink::Invert),
            Verb::Erase => {
                let pattern = self.back_pattern.clone();
                self.ink(&pattern, 8)?
            }
            Verb::Fill => {
                let pattern = self.fill_pattern.clone();
                self.ink(&pattern, 8)?
            }
        };
        let [wide, high] = self.pen_size;
        let [oval_x, oval_y] = self.oval.map(|side| side / 2.0);
        // With what is taken off on each side.
        let within = |x: f64, y: f64| -> Path {
            match shape {
                Shape::Rect(rect) => Path::rect(rect.inset(x, y)),
                Shape::Round(rect) => {
                    Path::round(rect.inset(x, y), (oval_x - x).max(0.0), (oval_y - y).max(0.0))
                }
                Shape::Oval(rect) => Path::oval(rect.inset(x, y)),
                _ => Path::default(),
            }
        };
        let rect = match shape {
            Shape::Rect(rect) | Shape::Round(rect) | Shape::Oval(rect) | Shape::Arc(rect, ..) => *rect,
            Shape::Polygon(points) => {
                if verb != Verb::Frame {
                    return self.put(Path::lines(points.iter().copied(), true), true, ink);
                }
                let mut path = Path::default();
                for pair in points.windows(2) {
                    self.out.budget.work(1)?;
                    path.add(&self.way(pair[0], pair[1]));
                }
                return self.put(path, false, ink);
            }
            Shape::Region(path) if verb != Verb::Frame => return self.put(path.as_ref().clone(), true, ink),
            Shape::Region(path) => {
                // The pen goes along its inside: a line of twice the pen, of which the outer half is cut off.
                let Some(Ink::Paint(paint)) = ink else { return Ok(()) };
                let path = path.as_ref().clone().through(&self.moved());
                let width = 2.0 * wide.max(high);
                let stroke = Stroke { paint, width, dashes: Vec::new(), cap: "butt", join: "miter" };
                let clip = self.out.clip().clone();
                let mut inside = clip.clone();
                inside.paths.push(Rc::new(path.clone()));
                self.out.set_clip(inside);
                self.out.shape(&path, true, Paint::None, Some(&stroke))?;
                self.out.set_clip(clip);
                return Ok(());
            }
        };
        if rect.is_empty() {
            return Ok(());
        }
        if let Shape::Arc(_, start, sweep) = *shape {
            // A pen that is half as wide as the arc's oval fills it.
            if verb != Verb::Frame || 2.0 * wide >= rect.width() || 2.0 * high >= rect.height() {
                let mut path = Path::default();
                path.go(rect.center());
                path.arc(rect, start, sweep, false);
                path.close();
                return self.put(path, false, ink);
            }
            if wide != high {
                self.out.lose(How::Approximated);
            }
            let Some(Ink::Paint(paint)) = ink else { return Ok(()) };
            let width = wide.min(high);
            let mut path = Path::default();
            path.arc(rect.inset(width / 2.0, width / 2.0), start, sweep, true);
            let stroke = Stroke { paint, width, dashes: Vec::new(), cap: "butt", join: "miter" };
            return self.out.shape(&path.through(&self.moved()), false, Paint::None, Some(&stroke));
        }
        if verb != Verb::Frame || 2.0 * wide >= rect.width() || 2.0 * high >= rect.height() {
            return self.put(within(0.0, 0.0), false, ink);
        }
        if let (true, Some(Ink::Paint(paint))) = (wide == high, &ink) {
            let path = within(wide / 2.0, high / 2.0).through(&self.moved());
            let stroke =
                Stroke { paint: *paint, width: wide, dashes: Vec::new(), cap: "butt", join: "miter" };
            return self.out.shape(&path, false, Paint::None, Some(&stroke));
        }
        let mut path = within(0.0, 0.0);
        path.add(&within(wide, high));
        self.put(path, true, ink)
    }
}

#[derive(Debug)]
enum Shape {
    Rect(Rect),
    Round(Rect),
    Oval(Rect),
    /// Where it begins and how far it goes on, in degrees from twelve o'clock.
    Arc(Rect, f64, f64),
    Polygon(Rc<[Point]>),
    Region(Rc<Path>),
}

enum Todo {
    Nothing,
    Line(Point, Point),
    Shape(Verb, Shape),
    Lost,
}

/// Passes over the data of an operation that draws nothing: comments for printers, how a screen shows chosen text, and codes that
/// Apple kept for later, whose lengths are told.
fn pass_over(bytes: &mut Bytes<'_>, code: u16) -> Option<()> {
    let len = match code {
        0x00 | 0x17..=0x19 | 0x1c | 0x1e | 0xb0..=0xcf | 0x8000..=0x80ff => 0,
        0x15 | 0xa0 => 2,
        0x1d | 0x1f => 6,
        0xa1 => {
            bytes.big()?;
            usize::from(bytes.big()?)
        }
        0x24..=0x27 | 0x2e | 0x2f | 0x92..=0x97 | 0x9c..=0x9f | 0xa2..=0xaf => usize::from(bytes.big()?),
        0xd0..=0xfe | 0x8100.. => bytes.big_long()? as usize,
        0x0100..=0x7fff => usize::from(code >> 8) * 2,
        _ => 0,
    };
    bytes.take(len).map(|_| ())
}
