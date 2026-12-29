//! Version 1. A unit is a 1200th of an inch, and colours are numbers in a table.

use docmeleon_core::{Error, How};
use docmeleon_packing::charset;

use super::{DOT, THIN, colors, count, patterns};
use crate::bytes::Bytes;
use crate::draw::{Blend, Drawing, Looks, Paint, Run, Stroke, Text};
use crate::image::{Dot, Dots, Image};
use crate::shape::{Matrix, Path, Point, Rect};

const INCH: f64 = 1200.0;
/// The character set of the PC.
const PC: u16 = 437;

struct Reader<'d> {
    out: &'d mut Drawing,
    height: f64,
    colors: Vec<Dot>,
    fill: (u8, u8),
    line: Line,
    letters: Letters,
}

#[derive(Clone, Copy, Debug)]
struct Line {
    style: u8,
    color: u8,
    width: f64,
}

/// How text looks and where it stands.
#[derive(Clone, Copy, Debug)]
struct Letters {
    height: f64,
    font: u16,
    across: u8,
    down: u8,
    color: u8,
    turn: f64,
}

pub(super) fn read(records: &[u8], out: &mut Drawing) -> Result<(), Error> {
    let mut reader = Reader {
        out,
        height: 0.0,
        colors: colors::all(true),
        fill: (0, 0),
        line: Line { style: 1, color: 0, width: 0.0 },
        letters: Letters { height: 200.0, font: 0xd50, across: 0, down: 0, color: 0, turn: 0.0 },
    };
    let mut bytes = Bytes::new(records);
    if bytes.rest().first() != Some(&15) {
        return Err(Error::NotThisFormat);
    }
    loop {
        let record = (|| {
            let kind = bytes.byte()?;
            let len = count(&mut bytes)?;
            Some((kind, bytes.take(len)?))
        })();
        let Some((kind, data)) = record else {
            reader.out.damage();
            return Ok(());
        };
        if kind == 16 {
            return Ok(());
        }
        reader.out.budget.work(1)?;
        let mut data = Bytes::new(data);
        match reader.step(kind, &mut data)? {
            // What says the same in the records of version 5.0 comes after it.
            Some(more) => _ = bytes.take(more.min(bytes.rest().len())),
            None => reader.out.damage(),
        }
    }
}

fn numbers<const N: usize>(bytes: &mut Bytes<'_>) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    for n in &mut out {
        *n = bytes.little_signed()?.into();
    }
    Some(out)
}

impl Reader<'_> {
    /// Does what a record says, and tells how much after it is to be passed over. None if it is too short.
    fn step(&mut self, kind: u8, bytes: &mut Bytes<'_>) -> Result<Option<usize>, Error> {
        match kind {
            1 => {
                let (Some(pattern), Some(color)) = (bytes.byte(), bytes.byte()) else { return Ok(None) };
                self.fill = (pattern, color);
            }
            2 => {
                let (Some(style), Some(color), Some(width)) = (bytes.byte(), bytes.byte(), bytes.little())
                else {
                    return Ok(None);
                };
                self.line = Line { style, color, width: width.into() };
            }
            5..=8 => {
                let path = match kind {
                    5 => numbers::<4>(bytes).map(|[x, y, x2, y2]| vec![[x, y], [x2, y2]]),
                    7 => numbers::<4>(bytes)
                        .map(|[x, y, wide, high]| Rect::of([x, y], [x + wide, y + high]).corners().to_vec()),
                    _ => bytes.little().map(|count| (0..count).map_while(|_| numbers(bytes)).collect()),
                };
                let Some(points) = path else { return Ok(None) };
                self.out.budget.work(points.len())?;
                self.shape(Path::lines(points, kind > 6), kind > 6)?;
            }
            9 => {
                let Some([x, y, wide, high, turn, from, to]) = numbers(bytes) else { return Ok(None) };
                let flags = bytes.little().unwrap_or(0);
                let oval = Rect::of([x - wide, y - high], [x + wide, y + high]);
                let sweep = to - from;
                let is_all = sweep.abs() >= 359.0 || sweep == 0.0;
                let mut path = Path::default();
                if is_all {
                    path = Path::oval(oval);
                } else {
                    if flags & 1 != 0 {
                        path.go([x, y]);
                    }
                    // Against the clock from three o'clock; seen with y down that is with the clock from there.
                    path.arc(
                        oval,
                        from + 90.0,
                        if sweep < 0.0 { sweep + 360.0 } else { sweep },
                        flags & 1 == 0,
                    );
                    if flags & 3 != 0 {
                        path.close();
                    }
                }
                let matrix = Matrix::moving(-x, -y).then(Matrix::turning(turn)).then(Matrix::moving(x, y));
                self.shape(path.through(&matrix), is_all || flags & 3 != 0)?;
            }
            11 => {
                let Some(image) = self.bitmap(bytes)? else { return Ok(None) };
                let Some((image, [x, y])) = image else { return Ok(Some(0)) };
                // It says how many of its dots go in an inch; the picture is made to hold it.
                let frame = self.out.frame;
                let size = [frame.width(), frame.height()];
                let own = [image.width as f64 / x * INCH, image.height as f64 / y * INCH];
                let fits = |at: usize| own[at].is_finite() && own[at] < size[at] * 0.9;
                let [wide, high] = if fits(0) && fits(1) { own } else { size };
                let to = Rect::of([0.0; 2], [wide, high]);
                let from = Rect::of([0.0; 2], [image.width as f64, image.height as f64]);
                self.out.image(image, Matrix::fitting(from, to), Blend::Over)?;
            }
            20 => {
                let Some([turn, x, y, x2, y2]) = numbers(bytes) else { return Ok(None) };
                let Some(image) = self.bitmap(bytes)? else { return Ok(None) };
                let Some((image, _)) = image else { return Ok(Some(0)) };
                let place = Rect::of(self.at([x, y]), self.at([x2, y2]));
                let from = Rect::of([0.0; 2], [image.width as f64, image.height as f64]);
                let [middle, down] = place.center();
                let matrix = Matrix::fitting(from, place);
                let turned = Matrix::moving(-middle, -down)
                    .then(Matrix::turning(-turn))
                    .then(Matrix::moving(middle, down));
                self.out.image(image, if turn == 0.0 { matrix } else { matrix.then(turned) }, Blend::Over)?;
            }
            12 => {
                let Some(len) = bytes.little() else { return Ok(None) };
                let Some([x, y]) = numbers(bytes) else { return Ok(None) };
                let text = bytes.rest();
                self.text([x, y], &text[..text.len().min(len.into())])?;
            }
            13 => {
                let read = (|| {
                    let [_, height] = numbers(bytes)?;
                    bytes.take(10)?;
                    let font = bytes.little()?;
                    bytes.byte()?;
                    let [across, down, color] = [bytes.byte()?, bytes.byte()?, bytes.byte()?];
                    let turn = bytes.little()?.into();
                    Some(Letters { height, font, across, down, color, turn })
                })();
                let Some(letters) = read else { return Ok(None) };
                self.letters = letters;
            }
            14 => {
                let (Some(start), Some(count)) = (bytes.little(), bytes.little()) else { return Ok(None) };
                let own = bytes.rest().as_chunks::<3>().0.iter().take(count.into());
                for (color, own) in self.colors.iter_mut().skip(start.into()).zip(own) {
                    *color = [own[0], own[1], own[2], 255];
                }
            }
            15 => {
                let (Some(_), Some(width), Some(height)) = (bytes.little(), bytes.little(), bytes.little())
                else {
                    return Ok(None);
                };
                self.height = height.into();
                self.out.frame = Rect::of([0.0; 2], [width.into(), height.into()]);
                self.out.per_inch = Some([INCH; 2]);
            }
            19 => {
                let (Some(equivalent), Some(count)) = (bytes.little_long(), bytes.little()) else {
                    return Ok(None);
                };
                let points: Vec<Point> = (0..count).map_while(|_| numbers(bytes)).collect();
                self.out.budget.work(points.len())?;
                let mut path = Path::default();
                if let Some((&first, rest)) = points.split_first() {
                    path.go(first);
                    for &[one, two, to] in rest.as_chunks().0 {
                        path.curve(one, two, to);
                    }
                }
                self.shape(path, false)?;
                return Ok(Some(equivalent as usize));
            }
            // Text of a later kind, after which the same comes as text of the first.
            24 | 26 => {
                let Some(equivalent) = bytes.little_long() else { return Ok(None) };
                if equivalent == 0 {
                    self.out.lose(How::Dropped);
                }
            }
            // Signs at points, and PostScript.
            4 | 17 | 27 => self.out.lose(How::Dropped),
            // How signs look, and where figures and charts begin.
            _ => {}
        }
        Ok(Some(0))
    }

    /// From the picture's plane, whose y goes up.
    fn at(&self, [x, y]: Point) -> Point {
        [x, self.height - y]
    }

    fn color(&self, number: u8) -> Dot {
        self.colors[usize::from(number)]
    }

    fn shape(&mut self, path: Path, is_closed: bool) -> Result<(), Error> {
        let path = path.through(&Matrix([1.0, 0.0, 0.0, -1.0, 0.0, self.height]));
        let (pattern, color) = self.fill;
        let fill = match pattern {
            0 => Paint::None,
            255 => Paint::Color(self.color(0)),
            _ if !is_closed => Paint::None,
            _ => match patterns::first(pattern) {
                Some((bits, is_exact)) => {
                    if !is_exact {
                        self.out.lose(How::Approximated);
                    }
                    let on = Paint::Color(self.color(color));
                    self.out.dotted(bits, [on, Paint::None], [DOT * INCH; 2], [0.0; 2])?
                }
                None => Paint::Color(self.color(color)),
            },
        };
        let fill = if is_closed { fill } else { Paint::None };
        let Line { style, color, width } = self.line;
        let unit = width.max(4.0 * THIN * INCH);
        // The description names them: long, medium and short dashes, dots, and one after the other.
        let dashes: &[f64] = match style {
            2 => &[6.0, 2.0],
            3 => &[1.0, 2.0],
            4 => &[6.0, 2.0, 1.0, 2.0],
            5 => &[4.0, 2.0],
            6 => &[6.0, 2.0, 1.0, 2.0, 1.0, 2.0],
            7 => &[2.0, 2.0],
            8 | 15 => &[6.0, 2.0, 1.0, 2.0, 6.0, 2.0],
            9 => &[9.0, 2.0],
            10 => &[1.0, 1.0],
            11 => &[1.0, 4.0],
            12 => &[4.0, 4.0],
            13 => &[4.0, 2.0, 2.0, 2.0, 4.0, 2.0],
            14 => &[6.0, 2.0, 2.0, 2.0, 6.0, 2.0],
            _ => &[],
        };
        let stroke = Stroke {
            paint: Paint::Color(self.color(color)),
            width: width.max(THIN * INCH),
            dashes: dashes.iter().map(|dash| dash * unit).collect(),
            cap: "butt",
            join: "miter",
        };
        self.out.shape(&path, true, fill, (style != 0).then_some(&stroke))
    }

    /// A bitmap and how many of its dots go in an inch. The first is none if the record is too short, the second if it is of a kind that
    /// there is not.
    #[allow(clippy::type_complexity)]
    fn bitmap(&mut self, bytes: &mut Bytes<'_>) -> Result<Option<Option<(Image, [f64; 2])>>, Error> {
        let mut next = || bytes.little();
        let (Some(width), Some(height), Some(bits), Some(x), Some(y)) =
            (next(), next(), next(), next(), next())
        else {
            return Ok(None);
        };
        let (width, height, bits) = (usize::from(width), usize::from(height), usize::from(bits));
        if !matches!(bits, 1 | 2 | 4 | 8) || width == 0 || height == 0 {
            self.out.lose(How::Dropped);
            return Ok(Some(None));
        }
        let mut colors = self.colors.clone();
        colors.truncate(1 << bits);
        if bits == 1 {
            // Black and white, not the first two of the table.
            colors = vec![self.color(0), self.color(15)];
        }
        let mut image = Image::few(width, height, colors, &mut self.out.budget)?;
        let row_len = (width * bits).div_ceil(8);
        let rows = self.unpack(bytes.rest(), row_len, height)?;
        if let Dots::Few(numbers, _) = &mut image.dots {
            let mask = ((1_u16 << bits) - 1) as u8;
            for (row, numbers) in rows.chunks(row_len).zip(numbers.chunks_mut(width)) {
                for (x, number) in numbers.iter_mut().enumerate() {
                    let byte = row.get(x * bits / 8).copied().unwrap_or(0);
                    *number = byte >> (8 - bits - x * bits % 8) & mask;
                }
            }
        }
        Ok(Some(Some((image, [x.into(), y.into()]))))
    }

    /// Rows packed as how often a byte comes, or how many are as they are.
    fn unpack(&mut self, data: &[u8], row_len: usize, height: usize) -> Result<Vec<u8>, Error> {
        let len = row_len * height;
        self.out.budget.memory(len)?;
        self.out.budget.work(len + data.len())?;
        let mut bytes = Bytes::new(data);
        let mut out: Vec<u8> = Vec::with_capacity(len);
        while out.len() < len {
            let some = (|| {
                match bytes.byte()? {
                    0x80 => {
                        let count = usize::from(bytes.byte()?);
                        out.resize(out.len() + count, 0xff);
                    }
                    0 => {
                        let count = usize::from(bytes.byte()?);
                        let last = out.len().checked_sub(row_len)?;
                        let row = out[last..].to_vec();
                        for _ in 0..count.min((len - out.len()) / row_len) {
                            out.extend(&row);
                        }
                    }
                    n if n & 0x80 != 0 => {
                        let byte = bytes.byte()?;
                        out.resize(out.len() + usize::from(n & 0x7f), byte);
                    }
                    n => out.extend(bytes.take(n.into())?),
                }
                Some(())
            })();
            if some.is_none() {
                self.out.damage();
                break;
            }
        }
        out.truncate(len);
        Ok(out)
    }

    fn text(&mut self, at: Point, text: &[u8]) -> Result<(), Error> {
        let Letters { height, font, across, down, color, turn } = self.letters;
        let name = match font >> 8 {
            0x11 => "Helvetica",
            0x19 => "Times",
            _ => "Courier",
        };
        let at = self.at(at);
        // The cell's height is that of a line; its letters are a little less.
        let size = height.abs() * 0.9;
        let below = match down {
            0 => 0.0,
            1 => 0.35,
            2 => 0.7,
            3 => -0.2,
            _ => 0.8,
        };
        let matrix =
            Matrix::moving(-at[0], -at[1]).then(Matrix::turning(-turn)).then(Matrix::moving(at[0], at[1]));
        let text = charset::decode(PC, text).chars().filter(|c| !c.is_control()).collect();
        let looks = Looks { fill: Paint::Color(self.color(color)), ..Looks::plain(name, size) };
        self.out.text(&Text {
            runs: &[Run { text, looks }],
            at: [at[0], at[1] + below * size],
            matrix: if turn == 0.0 { Matrix::SAME } else { matrix },
            anchor: match across {
                1 => "middle",
                2 => "end",
                _ => "start",
            },
            length: None,
        })
    }
}
