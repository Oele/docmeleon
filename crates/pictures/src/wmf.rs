//! Metafiles of Windows (Microsoft, [MS-WMF]): records of what a program told Windows to draw. A record is its length in words, what
//! to do, and the numbers for that, the last one first. All have their lowest byte first.

mod bitmaps;
mod text;

use std::rc::Rc;

use docmeleon_core::{Error, How};

use crate::bytes::Bytes;
use crate::draw::{Clip, Drawing, Paint, Stroke};
use crate::image::{BLACK, Dot, Image, WHITE};
use crate::shape::{Matrix, Path, Point, Rect, outline};

/// What a program made to draw with.
#[derive(Clone, Debug)]
enum Object {
    Pen(Pen),
    Brush(Brush),
    Font(Rc<text::Font>),
    Palette(Rc<[Dot]>),
    Region(Rc<Path>),
    Unknown,
}

#[derive(Clone, Copy, Debug)]
struct Pen {
    style: u16,
    /// In the units of the picture; 0 is as thin as can be.
    width: f64,
    color: Dot,
}

#[derive(Clone, Debug)]
enum Brush {
    None,
    Color(Dot),
    /// One of six kinds of lines.
    Hatch(u16, Dot),
    /// A bitmap, and whether its black and white are the colours of text and of what is behind it.
    Image(Rc<Image>, bool),
}

/// Everything that a record may set, and that a picture may put aside and take back.
#[derive(Clone, Debug)]
struct State {
    /// What of the picture's plane is put where in the frame.
    window: [Point; 2],
    viewport: [Point; 2],
    /// How large a unit is, in the frame's, where that is fixed. Then y goes up.
    unit: Option<f64>,
    fore: Dot,
    back: Dot,
    is_opaque: bool,
    /// How what is drawn goes over what is there.
    mode: u16,
    is_even: bool,
    align: u16,
    letter_space: f64,
    word_space: f64,
    at: Point,
    pen: Pen,
    brush: Brush,
    font: Rc<text::Font>,
    palette: Rc<[Dot]>,
    clip: Clip,
}

struct Reader<'d> {
    out: &'d mut Drawing,
    objects: Vec<Option<Object>>,
    state: State,
    saved: Vec<State>,
}

/// A line without a width is half a point thick, or where the size is not known the 600th part of the picture.
const THIN: f64 = 1.0 / 144.0;
const THIN_PART: f64 = 1.0 / 600.0;

/// Reads a picture.
pub(crate) fn read(data: &[u8], out: &mut Drawing) -> Result<(), Error> {
    read_into(data, out, None)
}

/// Reads one that is a part of another, where it fills `place`.
pub(crate) fn read_into(data: &[u8], out: &mut Drawing, place: Option<Rect>) -> Result<(), Error> {
    let mut bytes = Bytes::new(data);
    let mut window = [[0.0; 2], [0.0; 2]];
    if data.starts_with(&[0xd7, 0xcd, 0xc6, 0x9a]) {
        bytes.at = 6;
        let mut next = || bytes.little_signed().map(f64::from);
        let box_of = (|| Some([[next()?, next()?], [next()?, next()?]]))();
        let per_inch = bytes.little().filter(|&n| n > 0);
        bytes.at = 22;
        if let Some([[left, top], [right, bottom]]) = box_of
            && left != right
            && top != bottom
        {
            window = [[left, top], [right - left, bottom - top]];
            if place.is_none() {
                out.frame = Rect::of([0.0; 2], window[1].map(f64::abs));
                out.per_inch = per_inch.map(|n| [n.into(); 2]);
            }
        }
    }
    let start = bytes.at;
    let kind = bytes.little();
    let head = bytes.little();
    if !matches!((kind, head), (Some(1 | 2), Some(9))) || data.len() < start + 18 {
        return Err(Error::NotThisFormat);
    }
    bytes.at = start + 18;
    let state = State {
        window,
        viewport: place.map_or([[0.0; 2], window[1].map(f64::abs)], |place| {
            [[place.left, place.top], [place.width(), place.height()]]
        }),
        unit: None,
        fore: BLACK,
        back: WHITE,
        is_opaque: true,
        mode: 13,
        is_even: true,
        align: 0,
        letter_space: 0.0,
        word_space: 0.0,
        at: [0.0; 2],
        pen: Pen { style: 0, width: 0.0, color: BLACK },
        brush: Brush::Color(WHITE),
        font: Rc::default(),
        palette: Rc::default(),
        clip: Clip::default(),
    };
    let mut reader = Reader { out, objects: Vec::new(), state, saved: Vec::new() };
    reader.state.clip = reader.out.clip().clone();
    loop {
        let head = bytes.little_long().zip(bytes.little());
        let Some((len, code)) = head else {
            reader.out.damage();
            return Ok(());
        };
        if code == 0 {
            return Ok(());
        }
        let Some(record) = (len as usize)
            .checked_sub(3)
            .and_then(|words| words.checked_mul(2))
            .and_then(|len| bytes.take(len))
        else {
            reader.out.damage();
            return Ok(());
        };
        reader.out.budget.work(1)?;
        if reader.step(code, record)?.is_none() {
            reader.out.damage();
        }
    }
}

/// Reads numbers in the order in which they are.
fn numbers<const N: usize>(bytes: &mut Bytes<'_>) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    for n in &mut out {
        *n = bytes.little_signed()?.into();
    }
    Some(out)
}

impl Reader<'_> {
    /// Does what a record says. None if it is too short.
    fn step(&mut self, code: u16, record: &[u8]) -> Result<Option<()>, Error> {
        let mut bytes = Bytes::new(record);
        // Bitmaps and text see to themselves.
        match code {
            0x0922 | 0x0940 | 0x0b23 | 0x0b41 | 0x0d33 | 0x0f43 => return self.bitmap(code, record),
            0x0521 | 0x0a32 => return self.text(code, record),
            _ => {}
        }
        if let Some(object) = self.object(code, record)? {
            let place = self.objects.iter().position(Option::is_none).unwrap_or(self.objects.len());
            if place == self.objects.len() {
                self.out.budget.memory(size_of::<Option<Object>>())?;
                self.objects.push(None);
            }
            self.objects[place] = Some(object);
            return Ok(Some(()));
        }
        if let Some(is_read) = self.set(code, &mut bytes)? {
            return Ok(is_read.then_some(()));
        }
        self.draw(code, &mut bytes)
    }

    /// The thing that a record makes, if it makes one.
    fn object(&mut self, code: u16, record: &[u8]) -> Result<Option<Object>, Error> {
        let mut bytes = Bytes::new(record);
        Ok(Some(match code {
            0x02fa => {
                let pen = |bytes: &mut Bytes<'_>| {
                    let style = bytes.little()?;
                    let [width, _] = numbers(bytes)?;
                    Some(Pen { style, width: width.abs(), color: self.color(bytes.little_long()?) })
                };
                pen(&mut bytes).map_or(Object::Unknown, Object::Pen)
            }
            0x02fc => {
                let brush = |bytes: &mut Bytes<'_>| {
                    let (style, color, hatch) = (bytes.little()?, bytes.little_long()?, bytes.little()?);
                    Some(match style {
                        0 => Brush::Color(self.color(color)),
                        2 => Brush::Hatch(hatch, self.color(color)),
                        1 => Brush::None,
                        _ => Brush::Color(BLACK),
                    })
                };
                brush(&mut bytes).map_or(Object::Unknown, Object::Brush)
            }
            0x0142 | 0x01f9 => {
                let brush = self.pattern_brush(code, record)?;
                brush.map_or(Object::Unknown, Object::Brush)
            }
            0x02fb => text::Font::read(record).map_or(Object::Unknown, |font| Object::Font(Rc::new(font))),
            0x00f7 => {
                bytes.little();
                let count = bytes.little().unwrap_or(0);
                let colors = bytes.rest().as_chunks::<4>().0.iter().take(count.into());
                self.out.budget.memory(record.len())?;
                Object::Palette(colors.map(|color| [color[0], color[1], color[2], 255]).collect())
            }
            0x06ff => {
                self.out.budget.memory(record.len() * 8)?;
                region(record).map_or(Object::Unknown, |path| Object::Region(Rc::new(path)))
            }
            // A bitmap to draw on, and such.
            0x00f8 | 0x02fd | 0x06fe => Object::Unknown,
            _ => return Ok(None),
        }))
    }

    /// A colour: as it is, or by its number in the palette.
    fn color(&self, n: u32) -> Dot {
        let [red, green, blue, kind] = n.to_le_bytes();
        if kind == 1 {
            return self.state.palette.get(usize::from(red)).copied().unwrap_or(BLACK);
        }
        [red, green, blue, 255]
    }

    /// Changes how the next things are drawn. None if the record does something else, or else whether it was long enough.
    fn set(&mut self, code: u16, bytes: &mut Bytes<'_>) -> Result<Option<bool>, Error> {
        let state = &mut self.state;
        let done = (|| {
            match code {
                0x001e | 0x0127 | 0x01f0 | 0x012c | 0x012d | 0x0234 | 0x0415 | 0x0416 | 0x0220 => {}
                0x0201 => state.back = [bytes.byte()?, bytes.byte()?, bytes.byte()?, 255],
                0x0209 => state.fore = [bytes.byte()?, bytes.byte()?, bytes.byte()?, 255],
                0x0102 => state.is_opaque = bytes.little()? != 1,
                0x0103 => {
                    // Tenths and hundredths of millimetres, hundredths and thousandths of inches, and twips.
                    let mode = bytes.little()?;
                    let of = [1.0 / 254.0, 1.0 / 2540.0, 0.01, 0.001, 1.0 / 1440.0];
                    let inch = usize::from(mode).checked_sub(2).and_then(|at| of.get(at));
                    if inch.is_some() && self.out.frame.is_empty() {
                        self.out.per_inch.get_or_insert([1440.0; 2]);
                    }
                    let per_inch = self.out.per_inch.map_or(1440.0, |[across, _]| across);
                    state.unit = inch.map(|inch| inch * per_inch);
                }
                0x0104 => state.mode = bytes.little()?,
                0x0106 => state.is_even = bytes.little()? != 2,
                0x0108 => state.letter_space = bytes.little_signed()?.into(),
                0x012e => state.align = bytes.little()?,
                0x020a => {
                    let [extra, count] = numbers(bytes)?;
                    state.word_space = if count > 0.0 { extra / count } else { 0.0 };
                }
                0x020b => {
                    let [y, x] = numbers(bytes)?;
                    state.window[0] = [x, y];
                }
                0x020c => {
                    let [y, x] = numbers(bytes)?;
                    if x != 0.0 && y != 0.0 {
                        state.window[1] = [x, y];
                        // The first one is what fills the frame.
                        if self.out.frame.is_empty() {
                            self.out.frame = Rect::of([0.0; 2], [x.abs(), y.abs()]);
                            state.viewport[1] = [x.abs(), y.abs()];
                        }
                    }
                }
                0x020d | 0x0211 => {
                    let [y, x] = numbers(bytes)?;
                    let [old_x, old_y] = if code == 0x020d { [0.0; 2] } else { state.viewport[0] };
                    state.viewport[0] = [old_x + x, old_y + y];
                }
                0x020e => {
                    let [y, x] = numbers(bytes)?;
                    if x != 0.0 && y != 0.0 {
                        state.viewport[1] = [x, y];
                        if self.out.frame.is_empty() {
                            self.out.frame = Rect::of([0.0; 2], [x.abs(), y.abs()]);
                        }
                    }
                }
                0x020f => {
                    let [y, x] = numbers(bytes)?;
                    state.window[0] = [state.window[0][0] + x, state.window[0][1] + y];
                }
                0x0410 | 0x0412 => {
                    let [y_down, y_up, x_down, x_up] = numbers(bytes)?;
                    if y_down * y_up * x_down * x_up != 0.0 {
                        let size = if code == 0x0410 { &mut state.window[1] } else { &mut state.viewport[1] };
                        *size = [size[0] * x_up / x_down, size[1] * y_up / y_down];
                    }
                }
                0x0214 => {
                    let [y, x] = numbers(bytes)?;
                    state.at = [x, y];
                }
                // How a printer or a screen of the time went about it, and what programs told each other.
                0x0035 | 0x0037 | 0x0105 | 0x0107 | 0x0139 | 0x0149 | 0x0231 | 0x0436 | 0x0626 => {}
                _ => return Some(false),
            }
            Some(true)
        })();
        match done {
            Some(true) => self.choose(code, bytes),
            Some(false) => Ok(None),
            None => Ok(Some(false)),
        }
    }

    /// The rest of that: what has to do with things that were made, with what was put aside and with the clip.
    fn choose(&mut self, code: u16, bytes: &mut Bytes<'_>) -> Result<Option<bool>, Error> {
        match code {
            0x001e => {
                self.out.budget.depth(self.saved.len())?;
                self.saved.push(self.state.clone());
            }
            0x0127 => {
                let Some(which) = bytes.little_signed() else { return Ok(Some(false)) };
                let which = isize::from(which);
                let left = if which < 0 { self.saved.len() as isize + which } else { which - 1 };
                if let Ok(left) = usize::try_from(left)
                    && let Some(state) = self.saved.get(left)
                {
                    self.state = state.clone();
                    self.saved.truncate(left);
                    self.out.set_clip(self.state.clip.clone());
                }
            }
            0x01f0 | 0x012c | 0x012d | 0x0234 => {
                let Some(at) = bytes.little().map(usize::from) else { return Ok(Some(false)) };
                if code == 0x012c && at == 0 && !matches!(self.objects.first(), Some(Some(Object::Region(_))))
                {
                    self.state.clip = Clip::default();
                    self.out.set_clip(Clip::default());
                    return Ok(Some(true));
                }
                let Some(object) = self.objects.get_mut(at) else { return Ok(Some(true)) };
                if code == 0x01f0 {
                    *object = None;
                    return Ok(Some(true));
                }
                match object.clone() {
                    Some(Object::Pen(pen)) => self.state.pen = pen,
                    Some(Object::Brush(brush)) => self.state.brush = brush,
                    Some(Object::Font(font)) => self.state.font = font,
                    Some(Object::Palette(palette)) => self.state.palette = palette,
                    Some(Object::Region(path)) => {
                        // It is told in the frame's own units.
                        self.state.clip = Clip { rect: path.bounds(), paths: vec![path] };
                        self.out.set_clip(self.state.clip.clone());
                    }
                    Some(Object::Unknown) => self.out.lose(How::Dropped),
                    None => {}
                }
            }
            0x0415 | 0x0416 => {
                let Some([bottom, right, top, left]) = numbers(bytes) else { return Ok(Some(false)) };
                let rect = self.rect([left, top, right, bottom]);
                if code == 0x0416 {
                    self.state.clip.and_rect(rect);
                } else {
                    // All but this: twice within is a hole.
                    let mut path = Path::rect(self.out.frame.with(rect).inset(-1.0, -1.0));
                    path.add(&Path::rect(rect));
                    self.out.budget.memory(size_of_val(&path) + 10 * size_of::<Point>())?;
                    self.out.budget.depth(self.state.clip.paths.len())?;
                    self.state.clip.paths.push(Rc::new(path));
                }
                self.out.set_clip(self.state.clip.clone());
            }
            0x0220 => {
                let Some([y, x]) = numbers(bytes) else { return Ok(Some(false)) };
                let [x, y] = self.matrix().apart([x, y]);
                let matrix = Matrix::moving(x, y);
                let clip = &mut self.state.clip;
                clip.rect = clip.rect.map(|rect| {
                    let [a, _, b, _] = rect.corners().map(|corner| matrix.at(corner));
                    Rect::of(a, b)
                });
                for path in &mut clip.paths {
                    self.out.budget.memory(path.len() * size_of::<[Point; 3]>())?;
                    *path = Rc::new(path.as_ref().clone().through(&matrix));
                }
                self.out.set_clip(self.state.clip.clone());
            }
            _ => {}
        }
        Ok(Some(true))
    }

    /// From the picture's plane into the frame.
    fn matrix(&self) -> Matrix {
        let State { window: [[x, y], [wide, high]], viewport: [[to_x, to_y], [to_wide, to_high]], .. } =
            self.state;
        let [across, down] = match self.state.unit {
            Some(unit) => [unit, -unit],
            None if wide == 0.0 || high == 0.0 => [1.0; 2],
            None => [to_wide / wide, to_high / high],
        };
        Matrix([across, 0.0, 0.0, down, to_x - x * across, to_y - y * down])
    }

    fn rect(&self, [left, top, right, bottom]: [f64; 4]) -> Rect {
        let matrix = self.matrix();
        Rect::of(matrix.at([left, top]), matrix.at([right, bottom]))
    }

    /// How thick the thinnest line is.
    fn thin(&self) -> f64 {
        let side = self.out.frame.width().max(self.out.frame.height());
        self.out.per_inch.map_or(if side > 0.0 { side * THIN_PART } else { 1.0 }, |[inch, _]| inch * THIN)
    }

    fn stroke(&mut self) -> Option<Stroke> {
        let Pen { style, width, color } = self.state.pen;
        let color = match self.state.mode {
            1 => BLACK,
            16 => WHITE,
            11 => return None,
            _ => color,
        };
        let thin = self.thin();
        let width = (width * self.matrix().0[0].abs()).max(thin);
        // Lengths of the time: so many times as long as the line is thick.
        let dashes: &[f64] = match style & 15 {
            0 | 6 => &[],
            1 => &[3.0, 1.0],
            2 => &[1.0, 1.0],
            3 => &[3.0, 1.0, 1.0, 1.0],
            4 => &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0],
            5 => return None,
            _ => &[],
        };
        let unit = if width > 2.0 * thin { width } else { 4.0 * thin };
        Some(Stroke {
            paint: Paint::Color(color),
            width,
            dashes: dashes.iter().map(|dash| dash * unit).collect(),
            cap: match style & 0xf00 {
                0x100 => "square",
                0x200 => "butt",
                _ if dashes.is_empty() => "round",
                _ => "butt",
            },
            join: match style & 0xf000 {
                0x1000 => "bevel",
                0x2000 => "miter",
                _ => "round",
            },
        })
    }

    /// With what shapes are filled. None if they turn what is there into its opposite.
    fn fill(&mut self) -> Result<Option<Paint>, Error> {
        if matches!(self.state.brush, Brush::None) {
            return Ok(Some(Paint::None));
        }
        match self.state.mode {
            1 => return Ok(Some(Paint::Color(BLACK))),
            16 => return Ok(Some(Paint::Color(WHITE))),
            11 => return Ok(Some(Paint::None)),
            6 => return Ok(None),
            // Turned round where the brush is white, and left where it is black.
            7 | 10 if matches!(self.state.brush, Brush::Color(WHITE)) => {
                return Ok(if self.state.mode == 7 { None } else { Some(Paint::None) });
            }
            7 | 10 if matches!(self.state.brush, Brush::Color(BLACK)) => {
                return Ok(if self.state.mode == 7 { Some(Paint::None) } else { None });
            }
            13 => {}
            _ => self.out.lose(How::Approximated),
        }
        self.brush().map(Some)
    }

    fn brush(&mut self) -> Result<Paint, Error> {
        let dot = 1.5 * self.thin();
        let State { fore, back, is_opaque, .. } = self.state;
        let below = if is_opaque { Paint::Color(back) } else { Paint::None };
        match self.state.brush.clone() {
            Brush::None => Ok(Paint::None),
            Brush::Color(color) => Ok(Paint::Color(color)),
            Brush::Hatch(kind, color) => {
                const ACROSS: [Point; 2] = [[0.0, 0.5], [1.0, 0.5]];
                const DOWN: [Point; 2] = [[0.5, 0.0], [0.5, 1.0]];
                // With what of the next ones comes into the corners.
                const FALLING: [[Point; 2]; 3] =
                    [[[0.0, 0.0], [1.0, 1.0]], [[-0.5, 0.5], [0.5, 1.5]], [[0.5, -0.5], [1.5, 0.5]]];
                let rising = FALLING.map(|line| line.map(|[x, y]| [1.0 - x, y]));
                let lines = match kind {
                    0 => vec![ACROSS],
                    1 => vec![DOWN],
                    2 => FALLING.to_vec(),
                    3 => rising.to_vec(),
                    4 => vec![ACROSS, DOWN],
                    _ => [FALLING, rising].concat(),
                };
                self.out.hatched(8.0 * dot, &lines, dot, [Paint::Color(color), below])
            }
            Brush::Image(image, is_two) => {
                if is_two {
                    let mut image = image.as_ref().clone();
                    image.map(|dot| if dot == BLACK { fore } else { back });
                    return self.out.tiled(&image, [dot; 2], [0.0; 2]);
                }
                self.out.tiled(&image, [dot; 2], [0.0; 2])
            }
        }
    }

    /// Fills an outline and draws its line.
    fn shape(&mut self, path: Path, is_open: bool) -> Result<(), Error> {
        let stroke = self.stroke();
        let is_turned = matches!(self.state.mode, 6 | 7 | 10);
        if is_open {
            if is_turned || !matches!(self.state.mode, 1 | 11 | 13 | 16) {
                self.out.lose(How::Approximated);
            }
            return self.out.shape(&path, false, Paint::None, stroke.as_ref());
        }
        match self.fill()? {
            Some(fill) => self.out.shape(&path, self.state.is_even, fill, stroke.as_ref()),
            None => self.out.invert(&path, self.state.is_even),
        }
    }

    /// Draws. None if the record is too short.
    fn draw(&mut self, code: u16, bytes: &mut Bytes<'_>) -> Result<Option<()>, Error> {
        let matrix = self.matrix();
        match code {
            0x0213 => {
                let Some([y, x]) = numbers(bytes) else { return Ok(None) };
                let from = std::mem::replace(&mut self.state.at, [x, y]);
                self.shape(Path::lines([from, [x, y]], false).through(&matrix), true)?;
            }
            0x0324 | 0x0325 => {
                let Some(count) = bytes.little() else { return Ok(None) };
                self.out.budget.work(count.into())?;
                let points = (0..count).map_while(|_| numbers(bytes));
                let path = Path::lines(points, code == 0x0324).through(&matrix);
                self.shape(path, code == 0x0325)?;
            }
            0x0538 => {
                let Some(count) = bytes.little() else { return Ok(None) };
                let counts: Vec<u16> = (0..count).map_while(|_| bytes.little()).collect();
                let mut path = Path::default();
                for count in counts {
                    self.out.budget.work(count.into())?;
                    path.add(&Path::lines((0..count).map_while(|_| numbers(bytes)), true));
                }
                self.shape(path.through(&matrix), false)?;
            }
            0x0418 | 0x041b => {
                let Some([bottom, right, top, left]) = numbers(bytes) else { return Ok(None) };
                let rect = self.rect([left, top, right, bottom]);
                self.shape(if code == 0x0418 { Path::oval(rect) } else { Path::rect(rect) }, false)?;
            }
            0x061c => {
                let Some([high, wide, bottom, right, top, left]) = numbers(bytes) else { return Ok(None) };
                let [x, y] = matrix.apart([wide / 2.0, high / 2.0]);
                let rect = self.rect([left, top, right, bottom]);
                self.shape(Path::round(rect, x.abs(), y.abs()), false)?;
            }
            0x0817 | 0x081a | 0x0830 => {
                let Some([y2, x2, y1, x1, bottom, right, top, left]) = numbers(bytes) else {
                    return Ok(None);
                };
                let rect = self.rect([left, top, right, bottom]);
                if rect.is_empty() {
                    return Ok(Some(()));
                }
                let middle = rect.center();
                // After twelve o'clock, on the circle that was stretched into this oval.
                let angle = |x: f64, y: f64| {
                    let at = matrix.at([x, y]);
                    let (x, y) = ((at[0] - middle[0]) / rect.width(), (at[1] - middle[1]) / rect.height());
                    x.atan2(-y).to_degrees()
                };
                let (start, end) = (angle(x1, y1), angle(x2, y2));
                // Against the clock.
                let mut sweep = -(start - end).rem_euclid(360.0);
                if sweep == 0.0 {
                    sweep = -360.0;
                }
                let mut path = Path::default();
                if code == 0x081a {
                    path.go(middle);
                }
                path.arc(rect, start, sweep, code != 0x081a);
                if code != 0x0817 {
                    path.close();
                }
                self.shape(path, code == 0x0817)?;
            }
            0x041f => {
                let color = bytes.little_long().map(|n| self.color(n));
                let (Some(color), Some([y, x])) = (color, numbers(bytes)) else { return Ok(None) };
                let rect = self.rect([x, y, x + 1.0, y + 1.0]);
                self.out.shape(&Path::rect(rect), false, Paint::Color(color), None)?;
            }
            0x061d => {
                let operation = bytes.little_long();
                let (Some(operation), Some([high, wide, y, x])) = (operation, numbers(bytes)) else {
                    return Ok(None);
                };
                let rect = self.rect([x, y, x + wide, y + high]);
                self.pattern(rect, operation)?;
            }
            0x0228 | 0x0429 | 0x012a | 0x012b => {
                let Some(region) = bytes.little() else { return Ok(None) };
                let brush = if code & 0xff00 != 0x0100 { bytes.little() } else { None };
                let path = match self.objects.get(usize::from(region)) {
                    Some(Some(Object::Region(path))) => path.clone(),
                    _ => return Ok(Some(())),
                };
                if code == 0x012a {
                    self.out.invert(&path, true)?;
                    return Ok(Some(()));
                }
                let own = self.state.brush.clone();
                if let Some(Some(Some(Object::Brush(brush)))) =
                    brush.map(|brush| self.objects.get(usize::from(brush)))
                {
                    self.state.brush = brush.clone();
                }
                let paint = self.brush()?;
                self.state.brush = own;
                if code == 0x0429 {
                    let Some([high, wide]) = numbers(bytes) else { return Ok(None) };
                    let [x, y] = matrix.apart([wide, high]);
                    let width = 2.0 * x.abs().max(y.abs());
                    let stroke = Stroke { paint, width, dashes: Vec::new(), cap: "butt", join: "miter" };
                    let mut inside = self.state.clip.clone();
                    inside.paths.push(path.clone());
                    self.out.set_clip(inside);
                    self.out.shape(&path, true, Paint::None, Some(&stroke))?;
                    self.out.set_clip(self.state.clip.clone());
                } else {
                    self.out.shape(&path, true, paint, None)?;
                }
            }
            // Filling until another colour comes takes a screen, and the rest is not known.
            _ => self.out.lose(How::Dropped),
        }
        Ok(Some(()))
    }

    /// Fills a rectangle with the brush in one of the ways that are for bitmaps too.
    fn pattern(&mut self, rect: Rect, operation: u32) -> Result<(), Error> {
        let path = Path::rect(rect);
        let paint = match operation >> 16 & 0xff {
            0xf0 => self.brush()?,
            0x00 => Paint::Color(BLACK),
            0xff => Paint::Color(WHITE),
            0xaa => return Ok(()),
            0x55 | 0x5a => return self.out.invert(&path, false),
            _ => {
                self.out.lose(How::Approximated);
                self.brush()?
            }
        };
        self.out.shape(&path, false, paint, None)
    }
}

/// A region: bands, each with the places where it begins and ends.
fn region(record: &[u8]) -> Option<Path> {
    let mut bytes = Bytes { data: record, at: 10 };
    let count = bytes.little()?;
    bytes.take(10)?;
    // What an outline wants is where each row differs from the one above.
    let mut rows: Vec<(i32, Vec<i32>)> = Vec::new();
    for _ in 0..count {
        let numbers = bytes.little()?;
        let (top, bottom) = (bytes.little_signed()?.into(), bytes.little_signed()?.into());
        let row: Vec<i32> = (0..numbers).map_while(|_| bytes.little_signed().map(i32::from)).collect();
        bytes.little()?;
        match rows.last_mut() {
            Some((y, last)) if *y == top => last.extend(&row),
            _ => rows.push((top, row.clone())),
        }
        rows.push((bottom, row));
    }
    outline(&rows)
}
