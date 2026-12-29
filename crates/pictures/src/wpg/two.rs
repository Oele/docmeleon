//! Version 2. A record says how many of those after it belong to it, and they may have some of their own.

use docmeleon_core::{Error, How};

use super::{DOT, THIN, colors, count, patterns, text};
use crate::bytes::Bytes;
use crate::draw::{Blend, Drawing, Paint, Stroke, Text};
use crate::image::{BLACK, Dot, Dots, Image, WHITE};
use crate::shape::{Matrix, Path, Point, Rect};
use crate::wmf;

/// One record, without those that belong to it.
#[derive(Clone, Copy, Debug)]
struct Record<'a> {
    class: u8,
    kind: u8,
    /// How many belong to it.
    children: usize,
    data: &'a [u8],
}

/// The class of what is about the page itself.
const PAGE: u8 = 3;

/// The kinds of records.
mod kind {
    pub(super) const START: u8 = 1;
    pub(super) const END: u8 = 2;
    pub(super) const LAYER: u8 = 6;
    pub(super) const PEN_STYLE: u8 = 8;
    pub(super) const PATTERN: u8 = 9;
    pub(super) const PALETTE: u8 = 12;
    pub(super) const PALETTE_DEEP: u8 = 13;
    pub(super) const BITMAP_DATA: u8 = 14;
    pub(super) const TEXT_DATA: u8 = 15;
    pub(super) const OBJECT_IMAGE: u8 = 18;
    pub(super) const LINES: u8 = 21;
    pub(super) const SPLINE: u8 = 22;
    pub(super) const CURVES: u8 = 23;
    pub(super) const RECTANGLE: u8 = 24;
    pub(super) const COMPOUND: u8 = 26;
    pub(super) const BITMAP: u8 = 27;
    pub(super) const TEXT_LINE: u8 = 28;
    pub(super) const TEXT_BLOCK: u8 = 29;
    pub(super) const TEXT_PATH: u8 = 30;
    pub(super) const CHART: u8 = 31;
    pub(super) const GROUP: u8 = 32;
    pub(super) const CAPSULE: u8 = 33;
}

/// The flags of an object.
const TAPER: u16 = 1;
const MOVE: u16 = 2;
const SKEW: u16 = 4;
const SCALE: u16 = 8;
const TURN: u16 = 0x10;
const HAS_NUMBER: u16 = 0x20;
const LOCK: u16 = 0x80;
const LOCAL: u16 = 0x400;
const WINDING: u16 = 0x1000;
const FILL: u16 = 0x2000;
const CLOSE: u16 = 0x4000;
const FRAME: u16 = 0x8000;

/// With what shapes are filled and lines are drawn.
#[derive(Clone, Debug)]
struct State {
    pen: Dot,
    pen_width: f64,
    pen_style: u16,
    cap: &'static str,
    join: &'static str,
    brush: Brush,
}

#[derive(Clone, Debug)]
struct Brush {
    /// What kind of a gradient it is, or 0.
    kind: u8,
    /// Its colours from the inside, each with how far it is from there. If it is no gradient only the first counts.
    fore: Vec<(f64, Dot)>,
    back: Dot,
    pattern: u16,
    /// Of a gradient: how far it is turned, and where in the shape it begins.
    turn: f64,
    from: Point,
}

impl Default for Brush {
    fn default() -> Brush {
        Brush { kind: 0, fore: vec![(0.0, BLACK)], back: WHITE, pattern: 0, turn: 0.0, from: [0.5; 2] }
    }
}

struct Reader<'d, 'a> {
    out: &'d mut Drawing,
    bytes: Bytes<'a>,
    /// Whether places are told in two words.
    is_deep: bool,
    inch: f64,
    state: State,
    /// How the page is filled.
    page: Option<Brush>,
    is_hidden: bool,
    pen_styles: Vec<(u16, Vec<f64>)>,
    patterns: Vec<(u16, Image)>,
}

/// Lengths of the pen styles that are always there, in 1/291 of the longest; what is drawn and what is not, by turns.
const PEN_STYLES: [&[u16]; 16] = [
    &[],
    &[218, 73],
    &[145, 73],
    &[73, 73],
    &[36, 36],
    &[18, 18],
    &[18, 55],
    &[18, 55, 18, 55, 18, 127],
    &[164, 55, 18, 55],
    &[145, 36, 138, 36, 18, 36],
    &[91, 55, 91, 55, 18, 55],
    &[91, 36, 91, 36, 18, 36, 18, 36],
    &[182, 73, 73, 73],
    &[182, 36, 55, 36, 55, 36],
    &[255, 73, 255, 73, 73, 73],
    &[273, 36, 273, 36, 55, 36, 55, 36],
];
/// They are thought to be in 1200ths of an inch, as text is.
const STYLE_INCH: f64 = 1200.0;

pub(super) fn read(records: &[u8], out: &mut Drawing) -> Result<(), Error> {
    let mut reader = Reader {
        out,
        bytes: Bytes::new(records),
        is_deep: false,
        inch: 1200.0,
        state: State {
            pen: BLACK,
            pen_width: 0.0,
            pen_style: 0,
            cap: "butt",
            join: "bevel",
            brush: Brush::default(),
        },
        page: None,
        is_hidden: false,
        pen_styles: Vec::new(),
        patterns: Vec::new(),
    };
    let start = reader.next().filter(|start| start.kind == kind::START).ok_or(Error::NotThisFormat)?;
    let matrix = reader.start(start)?.ok_or(Error::NotThisFormat)?;
    loop {
        if reader.bytes.rest().is_empty() {
            reader.out.damage();
            return Ok(());
        }
        let Some(record) = reader.next() else {
            reader.out.damage();
            return Ok(());
        };
        if record.kind == kind::END {
            return Ok(());
        }
        reader.object(record, &matrix, 0)?;
    }
}

impl<'a> Reader<'_, 'a> {
    fn next(&mut self) -> Option<Record<'a>> {
        let (class, kind) = (self.bytes.byte()?, self.bytes.byte()?);
        let children = count(&mut self.bytes)?;
        let len = count(&mut self.bytes)?;
        // What breaks off is shown as far as it goes.
        let data = self.bytes.take(len.min(self.bytes.rest().len()))?;
        Some(Record { class, kind, children, data })
    }

    /// Passes over the records that belong to one.
    fn skip(&mut self, count: usize) -> Result<(), Error> {
        let mut left = count;
        while left > 0 {
            self.out.budget.work(1)?;
            let Some(record) = self.next() else { return Ok(()) };
            left = (left - 1).saturating_add(record.children);
        }
        Ok(())
    }

    /// A place or a length.
    fn place(&self, bytes: &mut Bytes<'_>) -> Option<f64> {
        if self.is_deep {
            bytes.little_long().map(|n| f64::from(n.cast_signed()) / 65536.0)
        } else {
            bytes.little_signed().map(f64::from)
        }
    }

    fn point(&self, bytes: &mut Bytes<'_>) -> Option<Point> {
        Some([self.place(bytes)?, self.place(bytes)?])
    }

    fn rect(&self, bytes: &mut Bytes<'_>) -> Option<Rect> {
        Some(Rect::of(self.point(bytes)?, self.point(bytes)?))
    }

    /// The first record, and what puts the picture's plane, whose y goes up, where it shows.
    fn start(&mut self, start: Record<'a>) -> Result<Option<Matrix>, Error> {
        let mut bytes = Bytes::new(start.data);
        let head = (|| {
            let (across, down) = (bytes.little()?, bytes.little()?);
            self.is_deep = bytes.byte()? != 0;
            // What was shown of the plane, and what is drawn in it.
            let (view, extent) = (self.rect(&mut bytes)?, self.rect(&mut bytes));
            Some((across, down, if view.is_empty() { extent.unwrap_or(view) } else { view }))
        })();
        let Some((across, down, frame)) = head else { return Ok(None) };
        self.inch = if across == 0 { 1200.0 } else { across.into() };
        self.out.per_inch = Some([self.inch, if down == 0 { 1200.0 } else { down.into() }]);
        let matrix = Matrix([1.0, 0.0, 0.0, -1.0, -frame.left, frame.bottom]);
        if !frame.is_empty() {
            self.out.frame = Rect::of([0.0; 2], [frame.width(), frame.height()]);
        }
        let mut left = start.children;
        while left > 0 {
            left -= 1;
            let Some(record) = self.next() else { break };
            if record.class == PAGE && matches!(record.kind, 47..=53) {
                let blank = Brush { fore: vec![(0.0, WHITE)], ..Brush::default() };
                let mut brush = self.page.take().unwrap_or(blank);
                self.brush(record, &mut brush)?;
                self.page = Some(brush);
            }
            self.skip(record.children)?;
        }
        if let Some(brush) = self.page.take()
            && (brush.kind != 0
                || brush.pattern > 1
                || !matches!(brush.fore[..], [(_, WHITE | [_, _, _, 0])]))
        {
            let path = Path::rect(self.out.frame);
            let paint = self.paint(&brush, self.out.frame)?;
            self.out.shape(&path, false, paint, None)?;
        }
        Ok(Some(matrix))
    }

    /// Reads what may stand at the beginning of an object: flags, and what moves and turns it.
    fn head(&mut self, bytes: &mut Bytes<'_>) -> Option<(u16, Matrix)> {
        let flags = bytes.little()?;
        if flags & LOCK != 0 {
            bytes.take(4)?;
        }
        if flags & HAS_NUMBER != 0 && bytes.little()? & 0x8000 != 0 {
            bytes.take(2)?;
        }
        let mut matrix = Matrix::SAME;
        let mut fixed = || bytes.little_long().map(|n| f64::from(n.cast_signed()) / 65536.0);
        if flags & TURN != 0 {
            fixed()?;
        }
        if flags & (TURN | SCALE) != 0 {
            (matrix.0[0], matrix.0[3]) = (fixed()?, fixed()?);
        }
        if flags & (TURN | SKEW) != 0 {
            // What x adds to y, and y to x.
            (matrix.0[1], matrix.0[2]) = (fixed()?, fixed()?);
        }
        if flags & MOVE != 0 {
            for at in [4, 5] {
                let part = f64::from(bytes.little()?) / 65536.0;
                matrix.0[at] = f64::from(bytes.little_long()?.cast_signed()) + part;
            }
        }
        if flags & TAPER != 0 {
            bytes.take(8)?;
            self.out.lose(How::Approximated);
        }
        Some((flags, matrix))
    }

    /// Does what a record says, with all that belong to it.
    fn object(&mut self, record: Record<'a>, outer: &Matrix, depth: usize) -> Result<(), Error> {
        self.out.budget.depth(depth)?;
        self.out.budget.work(1)?;
        let Record { kind, children, data, .. } = record;
        let mut bytes = Bytes::new(data);
        if self.is_hidden && kind != kind::LAYER {
            return self.skip(children);
        }
        match kind {
            kind::LAYER => {
                self.is_hidden = data.get(2).is_some_and(|flags| flags & 2 != 0);
                self.skip(children)
            }
            37..=53 => {
                if record.class != PAGE {
                    self.set(record)?;
                }
                self.skip(children)
            }
            // Textures: a colour stands for them, which nobody tells here.
            61 | 63 => {
                self.out.lose(How::Dropped);
                self.skip(children)
            }
            kind::PEN_STYLE => {
                if let (Some(number), Some(count)) = (bytes.little(), bytes.little()) {
                    let count = 2 * usize::from(count).min(64);
                    let lengths = (0..count).map_while(|_| self.place(&mut bytes)).collect();
                    if self.pen_styles.len() < 256 {
                        self.pen_styles.insert(0, (number, lengths));
                    }
                }
                self.skip(children)
            }
            kind::PATTERN => {
                let number = bytes.little();
                let image = self.bitmap(children)?;
                if let (Some(number), Some(image)) = (number, image)
                    && self.patterns.len() < 256
                {
                    self.patterns.insert(0, (number, image));
                }
                Ok(())
            }
            kind::LINES..=kind::COMPOUND => self.shape(record, outer),
            kind::BITMAP => {
                let head = self.head(&mut bytes);
                let corners = self.point(&mut bytes).zip(self.point(&mut bytes));
                let image = self.bitmap(children)?;
                let (Some((_, matrix)), Some((from, to)), Some(image)) = (head, corners, image) else {
                    self.out.lose(How::Dropped);
                    return Ok(());
                };
                let (wide, high) = (image.width as f64, image.height as f64);
                // Its first row is where its second corner is: the lower one, if what lies under this turns it over.
                let fit =
                    Matrix([(to[0] - from[0]) / wide, 0.0, 0.0, (from[1] - to[1]) / high, from[0], to[1]]);
                self.out.image(image, fit.then(matrix).then(*outer), Blend::Over)
            }
            kind::TEXT_LINE | kind::TEXT_BLOCK => self.text(record, outer),
            kind::TEXT_PATH => {
                self.out.lose(How::Approximated);
                for _ in 0..children {
                    let Some(record) = self.next() else { return Ok(()) };
                    if matches!(record.kind, kind::TEXT_LINE | kind::TEXT_BLOCK) {
                        self.text(record, outer)?;
                    } else {
                        self.skip(record.children)?;
                    }
                }
                Ok(())
            }
            kind::GROUP | kind::CHART => {
                let Some((flags, matrix)) = self.head(&mut bytes) else {
                    self.out.damage();
                    return self.skip(children);
                };
                let matrix = matrix.then(*outer);
                let state = (flags & LOCAL != 0).then(|| self.state.clone());
                for _ in 0..children {
                    let Some(record) = self.next() else { return Ok(()) };
                    self.object(record, &matrix, depth + 1)?;
                }
                if let Some(state) = state {
                    self.state = state;
                }
                Ok(())
            }
            kind::CAPSULE => self.capsule(record, outer, depth),
            // What a program for editing needs, or notes.
            3..=5 | 7 | 10 | 11 | 16 | 17 | 34..=36 | 54..=60 | 62 => self.skip(children),
            _ => {
                self.out.lose(How::Dropped);
                self.skip(children)
            }
        }
    }

    /// One thing in several forms, of which one is to be drawn.
    fn capsule(&mut self, record: Record<'a>, outer: &Matrix, depth: usize) -> Result<(), Error> {
        let mut bytes = Bytes::new(record.data);
        let head = (|| {
            let (_, matrix) = self.head(&mut bytes)?;
            Some((matrix, self.rect(&mut bytes)?, bytes.little()?))
        })();
        let Some((matrix, place, _)) = head else {
            self.out.damage();
            return self.skip(record.children);
        };
        let matrix = matrix.then(*outer);
        // Its flags: only for editing, or only for showing.
        let forms: Vec<(u8, u8)> =
            bytes.rest().as_chunks::<8>().0.iter().map(|form| (form[0], form[2])).collect();
        const FOR_EDITING: u8 = 0x20;
        const PICTURE: u8 = 2;
        const METAFILE: u8 = 31;
        let can = |form: &(u8, u8)| matches!(form.0, PICTURE | METAFILE);
        let best = forms
            .iter()
            .position(|form| can(form) && form.1 & FOR_EDITING == 0)
            .or_else(|| forms.iter().position(can));
        if best.is_none() {
            self.out.lose(How::Dropped);
        }
        for at in 0..record.children {
            let Some(image) = self.next() else { return Ok(()) };
            if best != Some(at) || image.kind != kind::OBJECT_IMAGE {
                self.skip(image.children)?;
                continue;
            }
            let mut data = Bytes::new(image.data);
            let _ = data.little().and_then(|len| data.take(len.into()));
            if forms.get(at).is_some_and(|form| form.0 == METAFILE) {
                let place = Rect::around(place.corners().map(|corner| matrix.at(corner))).unwrap_or(place);
                if wmf::read_into(data.rest(), self.out, Some(place)).is_err() {
                    self.out.lose(How::Dropped);
                }
                self.out.set_clip(crate::draw::Clip::default());
            } else {
                // The same kind of records again.
                let after = std::mem::replace(&mut self.bytes, Bytes::new(data.rest()));
                let state = self.state.clone();
                while !self.bytes.rest().is_empty() {
                    let Some(record) = self.next().filter(|record| record.kind != kind::END) else { break };
                    self.object(record, &matrix, depth + 1)?;
                }
                self.state = state;
                self.bytes = after;
            }
            self.skip(image.children)?;
        }
        Ok(())
    }

    /// Changes how the next shapes look.
    fn set(&mut self, record: Record<'a>) -> Result<(), Error> {
        let mut bytes = Bytes::new(record.data);
        let done = match record.kind {
            37 | 38 => color(&mut bytes, record.kind == 38).map(|color| self.state.pen = color),
            // What shows through the gaps of a pattern of the pen, and that pattern.
            39 | 40 => Some(()),
            41 => bytes.little().map(|style| self.state.pen_style = style),
            42 => bytes.little().map(|pattern| {
                if pattern != 0 {
                    self.out.lose(How::Approximated);
                }
            }),
            43 | 44 => (|| {
                let mut next = || {
                    if record.kind == 44 {
                        bytes.little_long().map(|n| f64::from(n.cast_signed()) / 65536.0)
                    } else {
                        bytes.little().map(f64::from)
                    }
                };
                let (wide, high) = (next()?, next()?);
                self.state.pen_width = wide.max(high);
                Some(())
            })(),
            45 => bytes.byte().map(|cap| {
                self.state.cap = match cap {
                    1 => "round",
                    2 => "square",
                    _ => "butt",
                };
            }),
            46 => bytes.byte().map(|join| {
                self.state.join = match join {
                    2 => "miter",
                    3 => "round",
                    _ => "bevel",
                };
            }),
            _ => {
                let mut brush = self.state.brush.clone();
                self.brush(record, &mut brush)?;
                self.state.brush = brush;
                Some(())
            }
        };
        if done.is_none() {
            self.out.damage();
        }
        Ok(())
    }

    /// Changes a brush.
    fn brush(&mut self, record: Record<'a>, brush: &mut Brush) -> Result<(), Error> {
        let mut bytes = Bytes::new(record.data);
        let is_deep = matches!(record.kind, 50 | 52);
        let done = (|| {
            match record.kind {
                47 | 48 => {
                    brush.turn = f64::from(bytes.little_long()?.cast_signed()) / 65536.0;
                    let mut next = || bytes.little().map(|n| f64::from(n) / 65535.0);
                    brush.from = [next()?, next()?];
                }
                49 | 50 => {
                    brush.kind = bytes.byte()?;
                    if brush.kind == 0 {
                        brush.fore = vec![(0.0, color(&mut bytes, is_deep)?)];
                        return Some(());
                    }
                    let count = usize::from(bytes.little()?);
                    let colors: Vec<Dot> = (0..count).map_while(|_| color(&mut bytes, is_deep)).collect();
                    // How far it is from each to the next.
                    let steps: Vec<f64> =
                        (1..colors.len()).map(|_| bytes.little().map_or(1.0, f64::from).max(1.0)).collect();
                    let all: f64 = steps.iter().sum::<f64>().max(1.0);
                    let mut at = 0.0;
                    brush.fore = Vec::with_capacity(colors.len());
                    for (number, color) in colors.into_iter().enumerate() {
                        brush.fore.push((at / all, color));
                        at += steps.get(number).copied().unwrap_or(0.0);
                    }
                    if brush.fore.is_empty() {
                        *brush = Brush::default();
                    }
                    brush.pattern = 0;
                }
                51 | 52 => brush.back = color(&mut bytes, is_deep)?,
                _ => brush.pattern = bytes.little()?,
            }
            Some(())
        })();
        if done.is_none() {
            self.out.damage();
        }
        self.out.budget.memory(record.data.len())
    }

    /// What a brush is for a shape of this size, in the frame's units.
    fn paint(&mut self, brush: &Brush, shape: Rect) -> Result<Paint, Error> {
        let first = brush.fore[0].1;
        if brush.kind != 0 && brush.fore.len() > 1 && !shape.is_empty() {
            // The first colour is where it begins, the last as far from there as the shape goes.
            let from =
                [shape.left + brush.from[0] * shape.width(), shape.bottom - brush.from[1] * shape.height()];
            let far = |along: Point| {
                let each =
                    shape.corners().map(|[x, y]| ((x - from[0]) * along[0] + (y - from[1]) * along[1]).abs());
                each.into_iter().fold(0.0, f64::max)
            };
            if brush.kind == 1 {
                // From the top to the bottom, if it is not turned.
                let along = Matrix::turning(-brush.turn).at([0.0, 1.0]);
                let far = far(along);
                let ends = [-far, far].map(|n| [from[0] + n * along[0], from[1] + n * along[1]]);
                let before = brush.fore.iter().rev().map(|&(at, color)| (0.5 - at / 2.0, color));
                let after = brush.fore.iter().map(|&(at, color)| (0.5 + at / 2.0, color));
                let stops: Vec<_> = before.chain(after).collect();
                return self.out.gradient(false, ends, &stops);
            }
            if !(3..=6).contains(&brush.kind) {
                self.out.lose(How::Approximated);
            }
            let far = shape.corners().map(|[x, y]| (x - from[0]).hypot(y - from[1]));
            let far = far.into_iter().fold(0.0, f64::max);
            return self.out.gradient(true, [from, [from[0] + far, from[1]]], &brush.fore);
        }
        let (fore, back) = (Paint::Color(first), Paint::Color(brush.back));
        let dot = [DOT * self.inch; 2];
        if let Some((_, image)) = self.patterns.iter().find(|known| known.0 == brush.pattern) {
            let mut image = image.clone();
            image.map(|dot| if dot == WHITE { brush.back } else { first });
            return self.out.tiled(&image, dot, [0.0; 2]);
        }
        let Some(bits) = patterns::second(brush.pattern) else { return Ok(fore) };
        self.out.dotted(bits, [fore, back], dot, [0.0; 2])
    }

    fn stroke(&self) -> Stroke {
        let State { pen, pen_width, pen_style, cap, join, .. } = self.state;
        let thin = THIN * self.inch;
        let dashes: Vec<f64> = match self.pen_styles.iter().find(|known| known.0 == pen_style) {
            Some((_, own)) if own.iter().sum::<f64>() > 0.0 => own.iter().map(|n| n.max(0.0)).collect(),
            _ => {
                let own = PEN_STYLES.get(usize::from(pen_style)).copied().unwrap_or(&[]);
                own.iter().map(|&n| f64::from(n) / STYLE_INCH * self.inch).collect()
            }
        };
        Stroke { paint: Paint::Color(pen), width: pen_width.max(thin), dashes, cap, join }
    }

    /// Draws a shape, or several that are one.
    fn shape(&mut self, record: Record<'a>, outer: &Matrix) -> Result<(), Error> {
        let mut bytes = Bytes::new(record.data);
        let Some((flags, matrix)) = self.head(&mut bytes) else {
            self.out.damage();
            return self.skip(record.children);
        };
        let mut path = Path::default();
        if record.kind == kind::COMPOUND {
            self.compound(record.children, &mut path, 0)?;
        } else {
            self.outline(record.kind, flags, &mut bytes, &mut path)?;
            self.skip(record.children)?;
        }
        let path = path.through(&matrix.then(*outer));
        let fill = match path.bounds() {
            Some(bounds) if flags & FILL != 0 => {
                let brush = self.state.brush.clone();
                self.paint(&brush, bounds)?
            }
            _ => Paint::None,
        };
        let stroke = self.stroke();
        self.out.shape(&path, flags & WINDING == 0, fill, (flags & FRAME != 0).then_some(&stroke))
    }

    /// The outlines of the shapes that are one: how each would look alone does not matter.
    fn compound(&mut self, children: usize, path: &mut Path, depth: usize) -> Result<(), Error> {
        self.out.budget.depth(depth)?;
        for _ in 0..children {
            self.out.budget.work(1)?;
            let Some(record) = self.next() else { return Ok(()) };
            if !(kind::LINES..=kind::COMPOUND).contains(&record.kind) {
                self.skip(record.children)?;
                continue;
            }
            let mut bytes = Bytes::new(record.data);
            let Some((flags, matrix)) = self.head(&mut bytes) else {
                self.out.damage();
                self.skip(record.children)?;
                continue;
            };
            let mut part = Path::default();
            if record.kind == kind::COMPOUND {
                self.compound(record.children, &mut part, depth + 1)?;
            } else {
                self.outline(record.kind, flags, &mut bytes, &mut part)?;
                self.skip(record.children)?;
            }
            path.add(&part.through(&matrix));
        }
        Ok(())
    }

    /// Adds the outline of one shape.
    fn outline(&mut self, kind: u8, flags: u16, bytes: &mut Bytes<'_>, path: &mut Path) -> Result<(), Error> {
        let is_closed = flags & CLOSE != 0;
        let done = match kind {
            kind::LINES | kind::SPLINE | kind::CURVES => bytes.little().map(|count| {
                let count = usize::from(count) * if kind == kind::CURVES { 3 } else { 1 };
                let points: Vec<Point> = (0..count).map_while(|_| self.point(bytes)).collect();
                match kind {
                    kind::LINES => path.add(&Path::lines(points, is_closed)),
                    kind::SPLINE => spline(&points, is_closed, path),
                    _ => curves(&points, is_closed, path),
                }
            }),
            kind::RECTANGLE => (|| {
                let rect = self.rect(bytes)?;
                let [x, y] = self.point(bytes).unwrap_or_default();
                path.add(&Path::round(rect, x, y));
                Some(())
            })(),
            _ => (|| {
                let [x, y] = self.point(bytes)?;
                let [wide, high] = self.point(bytes)?;
                let (from, to) = (self.point(bytes)?, self.point(bytes)?);
                let is_chord = bytes.byte().unwrap_or(0) & 1 != 0;
                let oval = Rect::of([x - wide, y - high], [x + wide, y + high]);
                if from == to {
                    path.add(&Path::oval(oval));
                    return Some(());
                }
                // Against the clock from three o'clock, on the circle that was stretched.
                let angle = |[x, y]: Point| (y / high).atan2(x / wide).to_degrees();
                let sweep = (angle(to) - angle(from)).rem_euclid(360.0);
                let is_wedge = is_closed && !is_chord;
                if is_wedge {
                    path.go([x, y]);
                }
                path.arc(oval, angle(from) + 90.0, sweep, !is_wedge);
                if is_closed {
                    path.close();
                }
                Some(())
            })(),
        };
        if done.is_none() {
            self.out.damage();
        }
        self.out.budget.work(path.len())?;
        self.out.budget.memory(path.len() * size_of::<[Point; 3]>())
    }

    /// Reads the bitmap in the records that belong to one: its colours, and its dots. Of several the last is the finest.
    fn bitmap(&mut self, children: usize) -> Result<Option<Image>, Error> {
        let mut colors = colors::all(false);
        let mut image = None;
        for _ in 0..children {
            let Some(record) = self.next() else { break };
            let mut bytes = Bytes::new(record.data);
            match record.kind {
                kind::PALETTE | kind::PALETTE_DEEP => {
                    let (start, count) = (bytes.little().unwrap_or(0), bytes.little().unwrap_or(0));
                    let is_deep = record.kind == kind::PALETTE_DEEP;
                    for place in colors.iter_mut().skip(start.into()).take(count.into()) {
                        let Some(color) = color(&mut bytes, is_deep) else { break };
                        *place = color;
                    }
                }
                kind::BITMAP_DATA => image = self.dots(&mut bytes, &colors)?,
                _ => {}
            }
            self.skip(record.children)?;
        }
        Ok(image)
    }

    fn dots(&mut self, bytes: &mut Bytes<'_>, colors: &[Dot]) -> Result<Option<Image>, Error> {
        let head = (|| Some((bytes.little()?, bytes.little()?, bytes.byte()?, bytes.byte()?)))();
        let Some((width, height, format, packing)) = head else { return Ok(None) };
        let (width, height) = (usize::from(width), usize::from(height));
        let bits = match format {
            1 => 1,
            2 => 2,
            3 => 4,
            4 | 12 => 8,
            5..=7 => 16,
            8 => 24,
            9 => 32,
            10 => 48,
            11 => 64,
            _ => return Ok(None),
        };
        if width == 0 || height == 0 {
            return Ok(None);
        }
        let row_len = (width * bits).div_ceil(8);
        let rows = if packing == 0 {
            bytes.rest().to_vec()
        } else {
            self.unpack(bytes.rest(), row_len, height, bits.div_ceil(8))?
        };
        let budget = &mut self.out.budget;
        if format <= 4 || format == 12 {
            let table = match format {
                12 => (0..=255).map(|n| [n, n, n, 255]).collect(),
                // What stands for the two colours of one that has no table: ink, and paper.
                1 => vec![colors[0], colors[1]],
                _ => colors[..1 << bits].to_vec(),
            };
            let mut image = Image::few(width, height, table, budget)?;
            if let Dots::Few(numbers, _) = &mut image.dots {
                let mask = ((1_u16 << bits) - 1) as u8;
                for (row, numbers) in rows.chunks(row_len).zip(numbers.chunks_mut(width)) {
                    for (x, number) in numbers.iter_mut().enumerate() {
                        let byte = row.get(x * bits / 8).copied().unwrap_or(0);
                        *number = byte >> (8 - bits - x * bits % 8) & mask;
                    }
                }
            }
            return Ok(Some(image));
        }
        let mut image = Image::full(width, height, budget)?;
        if let Dots::Full(dots) = &mut image.dots {
            for (row, dots) in rows.chunks(row_len).zip(dots.chunks_mut(width)) {
                for (dot, own) in dots.iter_mut().zip(row.chunks_exact(bits / 8)) {
                    let word = |at: usize| u16::from_le_bytes([own[at], own[at + 1]]);
                    let part = |n: u16, bits: u32| {
                        let most = (1_u32 << bits) - 1;
                        ((u32::from(n) & most) * 255 / most) as u8
                    };
                    *dot = match format {
                        5 => [own[1], own[1], own[1], 255],
                        6 => {
                            let n = word(0);
                            [part(n >> 11, 5), part(n >> 5, 6), part(n, 5), 255]
                        }
                        7 => {
                            let n = word(0);
                            [
                                part(n >> 10, 5),
                                part(n >> 5, 5),
                                part(n, 5),
                                if n >> 15 == 0 { 255 } else { 0 },
                            ]
                        }
                        8 => [own[0], own[1], own[2], 255],
                        9 => [own[0], own[1], own[2], 255 - own[3]],
                        10 => [own[1], own[3], own[5], 255],
                        _ => [own[1], own[3], own[5], 255 - own[7]],
                    };
                }
            }
        }
        Ok(Some(image))
    }

    /// Unpacks rows: a dot has so many bytes until the packing says otherwise.
    fn unpack(&mut self, data: &[u8], row_len: usize, height: usize, unit: usize) -> Result<Vec<u8>, Error> {
        let len = row_len * height;
        self.out.budget.memory(len)?;
        self.out.budget.work(len + data.len())?;
        let mut unit = unit;
        let mut bytes = Bytes::new(data);
        let mut out: Vec<u8> = Vec::with_capacity(len);
        let mut last: &[u8] = &[];
        // Where the row began that is to be put together with the one before.
        let mut mixed = None;
        while out.len() < len {
            let left = len - out.len();
            let code = bytes.byte();
            let some = (|| {
                let count = match code? {
                    0x7d | 0x7e => 0,
                    0x7f | 0xfd..=0xff => usize::from(bytes.byte()?) + 1,
                    n => usize::from(n & 0x7f) + 1,
                };
                match code? {
                    0x7d => unit = usize::from(bytes.byte()?).clamp(1, 8),
                    0x7e => mixed = Some(out.len()),
                    0x7f => out.resize(out.len() + (count * unit).min(left), 0),
                    0xff => out.resize(out.len() + (count * unit).min(left), 0xff),
                    0xfe => {
                        let start = out.len().checked_sub(row_len)?;
                        let row = out[start..].to_vec();
                        (0..count.min(left / row_len)).for_each(|_| out.extend(&row));
                    }
                    0xfd => (0..count).for_each(|_| out.extend(last)),
                    n if n & 0x80 != 0 => {
                        last = bytes.take(unit)?;
                        (0..count).for_each(|_| out.extend(last));
                    }
                    _ => out.extend(bytes.take(count * unit)?),
                }
                Some(())
            })();
            if some.is_none() {
                self.out.damage();
                break;
            }
            if let Some(start) = mixed
                && out.len() >= start + row_len
            {
                if start >= row_len {
                    for at in start..start + row_len {
                        out[at] ^= out[at - row_len];
                    }
                }
                mixed = None;
            }
        }
        out.truncate(len);
        Ok(out)
    }

    fn text(&mut self, record: Record<'a>, outer: &Matrix) -> Result<(), Error> {
        let mut bytes = Bytes::new(record.data);
        let is_block = record.kind == kind::TEXT_BLOCK;
        let head = (|| {
            let (_, matrix) = self.head(&mut bytes)?;
            if is_block {
                let place = self.rect(&mut bytes)?;
                return Some((matrix, place, 0, 0, 0.0));
            }
            bytes.little()?;
            let at = self.point(&mut bytes)?;
            let (across, down) = (bytes.byte()?, bytes.byte()?);
            let turn = bytes.little_long().map_or(0.0, |n| f64::from(n.cast_signed()) / 65536.0);
            Some((matrix, Rect::of(at, at), across, down, turn))
        })();
        let mut data: &[u8] = &[];
        for _ in 0..record.children {
            let Some(record) = self.next() else { break };
            if record.kind == kind::TEXT_DATA {
                data = record.data;
            }
            self.skip(record.children)?;
        }
        let Some((matrix, place, across, down, turn)) = head else {
            self.out.damage();
            return Ok(());
        };
        self.out.budget.memory(4 * data.len())?;
        self.out.budget.work(data.len())?;
        let (lines, lost) = text::lines(data);
        for _ in 0..lost {
            self.out.lose(How::Dropped);
        }
        let matrix = matrix.then(*outer);
        // Where the text begins, and a plane there in which y goes down.
        let mut y = 0.0;
        for mut line in lines {
            for run in &mut line.runs {
                run.looks.size *= self.inch;
            }
            let size = line.size * self.inch;
            let (x, anchor, baseline) = if is_block {
                let x = match line.anchor {
                    "middle" => place.width() / 2.0,
                    "end" => place.width(),
                    _ => 0.0,
                };
                (x, line.anchor, y + ABOVE * size)
            } else {
                let anchor = match across {
                    1 => "middle",
                    2 => "end",
                    _ => "start",
                };
                let below = match down {
                    0 => ABOVE,
                    1 => 0.7,
                    2 => 0.5,
                    4 => -0.2,
                    _ => 0.0,
                };
                (0.0, anchor, y + below * size)
            };
            // Lines of a block have a sixteenth of the letters between them.
            y += size * (1.0 + 1.0 / 16.0);
            let own = Matrix::turning(-turn).then(Matrix([1.0, 0.0, 0.0, -1.0, place.left, place.bottom]));
            let own = own.then(matrix);
            let [a, b, c, d, e, f] = own.0;
            let is_plain = [b, c] == [0.0; 2] && (a - 1.0).abs() < 1e-3 && (d - 1.0).abs() < 1e-3;
            let (at, matrix) =
                if is_plain { ([x + e, baseline + f], Matrix::SAME) } else { ([x, baseline], own) };
            self.out.text(&Text { runs: &line.runs, at, matrix, anchor, length: None })?;
        }
        Ok(())
    }
}

/// How much of the height of letters is above the baseline, about.
const ABOVE: f64 = 0.8;

/// A colour, of which the last part is how much shines through.
fn color(bytes: &mut Bytes<'_>, is_deep: bool) -> Option<Dot> {
    let mut next = || if is_deep { bytes.little().map(|n| (n >> 8) as u8) } else { bytes.byte() };
    Some([next()?, next()?, next()?, 255 - next()?])
}

/// Curves: each point has a place that draws the curve before it, and one that draws the curve after it.
fn curves(points: &[Point], is_closed: bool, path: &mut Path) {
    let Some((first, rest)) = points.as_chunks::<3>().0.split_first() else { return };
    path.go(first[1]);
    let mut after = first[2];
    for node in rest {
        path.curve(after, node[0], node[1]);
        after = node[2];
    }
    if is_closed {
        path.curve(after, first[0], first[1]);
        path.close();
    }
}

/// A smooth line that is drawn by its points and goes through the first and the last only: a B-spline of the third degree.
fn spline(points: &[Point], is_closed: bool, path: &mut Path) {
    let count = points.len();
    if count < 3 {
        path.add(&Path::lines(points.iter().copied(), is_closed));
        return;
    }
    let between = |a: Point, b: Point, part: f64| [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part];
    let at = |n: usize| if is_closed { points[n % count] } else { points[n.min(count - 1)] };
    // Between two points a third of the way there and back; halfway between those a piece ends.
    let knot = |n: usize| {
        let before = between(at(n + count - 1), at(n), 2.0 / 3.0);
        between(before, between(at(n), at(n + 1), 1.0 / 3.0), 0.5)
    };
    let ends = |n: usize| if !is_closed && (n == 0 || n == count - 1) { at(n) } else { knot(n) };
    path.go(ends(0));
    for n in 0..if is_closed { count } else { count - 1 } {
        path.curve(between(at(n), at(n + 1), 1.0 / 3.0), between(at(n), at(n + 1), 2.0 / 3.0), ends(n + 1));
    }
    if is_closed {
        path.close();
    }
}
