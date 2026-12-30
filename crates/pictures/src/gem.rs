//! Metafiles of GEM (Digital Research, "GEM Programmer's Guide", volume 1, appendix C): a header, and then what a program told GEM
//! to draw. A record is words of 16 bits with their lowest byte first: what to do, how many points and how many numbers follow, which
//! of a family it is, the points and the numbers.

mod bitmap;
mod patterns;
mod text;

use std::rc::Rc;

use docmeleon_core::{Error, How};

pub(crate) use bitmap::draw as draw_image;

use crate::draw::{Drawing, Paint, Stroke};
use crate::image::{Dot, WHITE};
use crate::shape::{Matrix, Path, Point, Rect};

/// What a record says after its first four words.
struct Record<'d> {
    /// Which of a family it is, for drawings and what only some devices know.
    kind: i16,
    points: &'d [[u8; 4]],
    numbers: &'d [[u8; 2]],
}

impl Record<'_> {
    fn number(&self, at: usize) -> Option<i16> {
        self.numbers.get(at).map(|&word| i16::from_le_bytes(word))
    }

    fn numbers<const N: usize>(&self, from: usize) -> Option<[i16; N]> {
        let words = self.numbers.get(from..)?.first_chunk::<N>()?;
        Some(words.map(i16::from_le_bytes))
    }

    /// A point as it is in the file.
    fn point(&self, at: usize) -> Option<Point> {
        self.points
            .get(at)
            .map(|&[a, b, c, d]| [i16::from_le_bytes([a, b]).into(), i16::from_le_bytes([c, d]).into()])
    }

    /// What is said of a point: the first byte is that of the first one, whatever the order of the bytes in words.
    fn mark(&self, point: usize) -> u8 {
        self.numbers.get(point / 2).map_or(0, |word| word[point % 2])
    }
}

/// A curve begins at this point: the next two draw it on, and the third is its end.
const CURVE: u8 = 1;
/// There is no line from the last point to this one.
const JUMP: u8 = 2;

/// With what something is drawn.
#[derive(Clone, Copy, Debug)]
enum Ink {
    Pen(i16),
    Color(Dot),
}

#[derive(Clone, Copy, Debug)]
struct Line {
    kind: i16,
    /// The dots of a line that is of the program's own.
    own: u16,
    width: f64,
    ink: Ink,
    /// How it begins and ends: 0 cut off, 1 an arrow, 2 round.
    ends: [i16; 2],
}

#[derive(Clone, Copy, Debug)]
struct Marker {
    kind: i16,
    height: f64,
    ink: Ink,
}

/// What line goes round a filled area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    None,
    /// The thinnest, in the colour of the area.
    Thin,
    /// One as others are.
    Line,
}

#[derive(Clone, Copy, Debug)]
struct Fill {
    /// 0 nothing, 1 all, 2 a pattern, 3 lines, 4 a pattern of the program's own.
    inside: i16,
    style: i16,
    own: [u16; 16],
    ink: Ink,
    /// How much of the colour there is in place of a pattern of dots, on what can show that.
    part: Option<f64>,
    edge: Edge,
}

/// What GEM/4 has more: an outline that is filled with colours that go over into each other.
#[derive(Clone, Debug, Default)]
struct Fountain {
    outline: Option<Rc<Path>>,
    /// Where the first colour is and where the second.
    axis: Option<[Point; 2]>,
    colors: Option<[Dot; 2]>,
}

struct Reader<'d> {
    out: &'d mut Drawing,
    /// From the picture's own plane into the frame, where y goes down and is as long as x.
    plane: Matrix,
    /// How many units go in an inch, or about that if the picture does not say it.
    inch: f64,
    pens: Vec<Dot>,
    /// How what is drawn goes over what is there: 1 with its white, 2 without, 3 turns that round, 4 is the white alone.
    mode: i16,
    line: Line,
    marker: Marker,
    fill: Fill,
    letters: text::Letters,
    fountain: Fountain,
}

/// How large a dot of a pattern and of a broken line is, and how thick the thinnest line, in inches.
const DOT: f64 = 1.0 / 75.0;
const THIN: f64 = 1.0 / 144.0;
/// How wide a picture is that does not say so, in inches, and with how few units in one.
const ABOUT: f64 = 7.0;
const FEWEST: f64 = 72.0;
/// How much of the picture has to be beyond what it says to be its end, before that is not believed.
const BEYOND: f64 = 1.0 / 16.0;
/// A tenth of a millimetre in inches.
const TENTH: f64 = 1.0 / 254.0;

/// Reads a picture.
pub(crate) fn read(data: &[u8], out: &mut Drawing) -> Result<(), Error> {
    let words = data.as_chunks::<2>().0;
    let word = |at: usize| words.get(at).map_or(0, |&word| i16::from_le_bytes(word));
    let len = usize::from(word(1).cast_unsigned());
    if word(0) != -1
        || !(14..=255).contains(&len)
        || words.len() < len
        || !(100..1000).contains(&word(2))
        || !matches!(word(3), 0 | 2)
    {
        return Err(Error::NotThisFormat);
    }
    let corners = |at: usize| [0, 2].map(|more| [f64::from(word(at + more)), f64::from(word(at + more + 1))]);
    let (drawn, window) = (corners(4), corners(10));
    let around = |[a, b]: [Point; 2]| Rect::of(a, b);
    let whole = around(window);
    // The window is told from its lower left corner; if it is not told, what y does is.
    let goes_up = if whole.height() > 0.0 { window[0][1] < window[1][1] } else { word(3) == 0 };
    let page = [word(8), word(9)].map(|side| f64::from(side) * TENTH);
    let known = |units: f64, inches: f64| (units > 0.0 && inches > 0.0).then(|| units / inches);
    let [across, down] = [known(whole.width(), page[0]), known(whole.height(), page[1])];
    let per_inch = across.or(down).map(|one| [across.unwrap_or(one), down.unwrap_or(one)]);
    // Units that are not square become so, but for what comes of rounding.
    let near = 0.02 + 1.0 / whole.width().min(whole.height()).max(1.0);
    let stretch = per_inch.map(|[x, y]| x / y).filter(|stretch| (stretch - 1.0).abs() > near).unwrap_or(1.0);
    let shown = around(drawn);
    let frame = match (shown.width() + shown.height() == 0.0, shown.is_empty()) {
        (true, _) => whole,
        (_, false) => shown,
        // Nothing but a line: what is drawn tells how thick.
        _ => Rect::default(),
    };
    let plane = if goes_up {
        Matrix([1.0, 0.0, 0.0, -stretch, -frame.left, frame.bottom * stretch])
    } else {
        Matrix([1.0, 0.0, 0.0, stretch, -frame.left, -frame.top * stretch])
    };
    out.frame = Rect::of([0.0; 2], [frame.width(), frame.height() * stretch]);
    out.per_inch = per_inch.map(|[x, _]| [x; 2]);
    let inch = per_inch.map_or((frame.width().max(frame.height()) / ABOUT).max(FEWEST), |[x, _]| x);
    let ink = Ink::Pen(1);
    let mut reader = Reader {
        out,
        plane,
        inch,
        pens: (0..256).map(patterns::pen).collect(),
        mode: 1,
        line: Line { kind: 1, own: 0xffff, width: 1.0, ink, ends: [0; 2] },
        marker: Marker { kind: 3, height: 1.0, ink },
        fill: Fill { inside: 0, style: 1, own: [0xffff; 16], ink, part: None, edge: Edge::Thin },
        letters: text::Letters::new(ink),
        fountain: Fountain::default(),
    };
    let records = &words[len..];
    if next(records).is_none() && records.first() != Some(&[0xff; 2]) {
        return Err(Error::NotThisFormat);
    }
    reader.records(records)?;
    // Some programs only counted what is left of the middle and above it.
    if shown.right <= 0.0
        && shown.bottom <= 0.0
        && !out.frame.is_empty()
        && let Some(drawn) = out.drawn()
    {
        let [left, top] = [out.frame.width(), out.frame.height()].map(|side| side * (1.0 + BEYOND));
        if drawn.right > left || drawn.bottom > top {
            let page = Rect::of(plane.at(window[0]), plane.at(window[1]));
            out.frame = out.frame.with(drawn.within(page));
        }
    }
    Ok(())
}

/// The next record, and what comes after it.
fn next(words: &[[u8; 2]]) -> Option<(i16, Record<'_>, &[[u8; 2]])> {
    let ([code, points, numbers, kind], rest) = words.split_first_chunk::<4>()?;
    let count = |word: &[u8; 2]| usize::from(u16::from_le_bytes(*word));
    let (points, rest) = rest.split_at_checked(2 * count(points))?;
    let (numbers, rest) = rest.split_at_checked(count(numbers))?;
    let points = points.as_flattened().as_chunks::<4>().0;
    Some((i16::from_le_bytes(*code), Record { kind: i16::from_le_bytes(*kind), points, numbers }, rest))
}

impl Reader<'_> {
    fn records(&mut self, mut rest: &[[u8; 2]]) -> Result<(), Error> {
        while rest.first() != Some(&[0xff; 2]) {
            let Some((code, record, after)) = next(rest) else {
                self.out.damage();
                break;
            };
            rest = after;
            self.out.budget.work(1 + record.points.len() + record.numbers.len())?;
            if self.step(code, &record)?.is_none() {
                self.out.damage();
            }
        }
        Ok(())
    }

    /// Does what a record says. None if it is too short.
    fn step(&mut self, code: i16, record: &Record<'_>) -> Result<Option<()>, Error> {
        match code {
            6..=9 | 11 | 114 | 241 => return self.draw(code, record),
            12 | 13 | 21 | 39 | 106 | 107 | 230 | 246 => {
                return Ok(self.letters.set(code, record, self.inch));
            }
            139..=141 => return Ok(self.fountain(code, record)),
            _ => {}
        }
        Ok(self.set(code, record))
    }

    /// Changes how the next things are drawn. None if the record is too short.
    fn set(&mut self, code: i16, record: &Record<'_>) -> Option<()> {
        let first = || record.number(0);
        let height = || record.point(0).map(|[_, height]| height);
        match code {
            14 => {
                let [pen, parts @ ..] = record.numbers::<4>(0)?;
                if let Some(pen) = usize::try_from(pen).ok().and_then(|pen| self.pens.get_mut(pen)) {
                    *pen = patterns::color(parts);
                }
            }
            15 => self.line.kind = first()?,
            16 => self.line.width = record.point(0)?[0],
            17 => self.line.ink = Ink::Pen(first()?),
            18 => self.marker.kind = first()?,
            19 => self.marker.height = height()?,
            20 => self.marker.ink = Ink::Pen(first()?),
            22 => self.letters.ink = Ink::Pen(first()?),
            23 => (self.fill.inside, self.fill.part) = (first()?, None),
            24 => (self.fill.style, self.fill.part) = (first()?, None),
            25 => self.fill.ink = Ink::Pen(first()?),
            32 => self.mode = first()?,
            104 => {
                // Whether there is one, or no word of that, and whether it is as other lines are.
                let is_there = first()?;
                let edge = if record.number(1) == Some(1) { Edge::Line } else { Edge::Thin };
                self.fill.edge = match (is_there, self.fill.edge) {
                    (0, _) | (-1, Edge::None) => Edge::None,
                    _ => edge,
                };
            }
            108 => self.line.ends = record.numbers(0)?,
            112 => self.fill.own = record.numbers::<16>(0)?.map(i16::cast_unsigned),
            113 => self.line.own = first()?.cast_unsigned(),
            // Which rectangle may be drawn on, or all of it.
            129 => {
                let mut clip = self.out.clip().clone();
                clip.rect = if first()? == 0 { None } else { Some(self.rect(record)?) };
                self.out.set_clip(clip);
            }
            133 => self.fill.part = Some(f64::from(first()?.clamp(0, 1000)) / 1000.0),
            138 => {
                let ink = Ink::Color(patterns::color(record.numbers(0)?));
                match record.kind {
                    0 => self.letters.ink = ink,
                    1 => self.fill.ink = ink,
                    2 => self.line.ink = ink,
                    3 => self.marker.ink = ink,
                    _ => {}
                }
            }
            5 => return self.escape(record),
            // Clearing the page, and what makes it show.
            3 | 4 => {}
            // Room between pairs of letters, and letters that slant so much or not.
            237 => {}
            253 if first()? == 0 => {}
            // Nothing at all.
            0 if record.points.is_empty() && record.numbers.is_empty() => {}
            // How far patterns are turned, how wide letters are, and what is only known of by its number.
            134 | 142 | 143 | 231 | 252 | 253 => self.out.lose(How::Approximated),
            // Filling until another colour comes takes a screen, and the rest is not known.
            _ => self.out.lose(How::Dropped),
        }
        Some(())
    }

    /// What is for some devices only. Programs also wrote with this what they wanted to find again: groups, their own shapes and the
    /// distance of points in which one draws.
    fn escape(&mut self, record: &Record<'_>) -> Option<()> {
        match record.kind {
            18500 => {
                let [what, parts @ ..] = record.numbers::<4>(0)?;
                let ink = Ink::Color(patterns::color(parts));
                match what {
                    17 => self.line.ink = ink,
                    20 => self.marker.ink = ink,
                    22 => self.letters.ink = ink,
                    25 => self.fill.ink = ink,
                    _ => {}
                }
            }
            18501 => self.letters.set_whole_height(record.point(0)?[1]),
            // A bitmap in another file, of which only the name is here, and text of a terminal.
            23 | 25 | 101 => self.out.lose(How::Dropped),
            _ => {}
        }
        Some(())
    }

    fn fountain(&mut self, code: i16, record: &Record<'_>) -> Option<()> {
        let is_off = record.numbers.len() <= 1 && record.points.is_empty();
        match code {
            139 if is_off => self.fountain = Fountain::default(),
            139 => self.fountain.outline = Some(Rc::new(self.path(record, true))),
            140 if is_off => self.fountain.axis = None,
            // Three points are how patterns are stretched.
            140 if record.points.len() == 2 => {
                let from = record.point(0)?;
                let [x, y] = record.point(1)?;
                self.fountain.axis =
                    Some([from, [from[0] + x, from[1] + y]].map(|point| self.plane.at(point)));
            }
            140 => {}
            _ if is_off => self.fountain.colors = None,
            _ => self.fountain.colors = Some([record.numbers(1)?, record.numbers(4)?].map(patterns::color)),
        }
        Some(())
    }

    /// Fills the outline that was told before, or if it has no colours of its own what of `path` is within it.
    fn fill_fountain(&mut self, outline: Rc<Path>, path: &Path) -> Result<(), Error> {
        let Fountain { axis: Some([from, to]), colors: Some([one, two]), .. } = self.fountain else {
            let own = self.out.clip().clone();
            let mut inside = own.clone();
            inside.paths.push(outline);
            self.out.set_clip(inside);
            self.area(path)?;
            self.out.set_clip(own);
            return Ok(());
        };
        self.out.lose(How::Approximated);
        let stops = [(0.0, one), (1.0, two)];
        let paint = if from == to {
            // From the middle outwards: the shape that comes is a circle.
            let reach = path.bounds().map_or(1.0, |bounds| bounds.width() / 2.0).max(1.0);
            self.out.gradient(true, [from, [from[0] + reach, from[1]]], &stops)?
        } else {
            self.out.gradient(false, [from, to], &stops)?
        };
        self.out.shape(&outline, true, paint, None)
    }

    /// A length across is as long in the frame, but one of nothing is a hair.
    fn width(&self, width: f64) -> f64 {
        width.max(self.inch * THIN)
    }

    /// How large a dot of a pattern is: never a part of a unit, which often is a dot of a screen.
    fn dot(&self) -> f64 {
        (self.inch * DOT).round().max(1.0)
    }

    fn color(&self, ink: Ink) -> Dot {
        match ink {
            Ink::Color(color) => color,
            Ink::Pen(pen) => usize::try_from(pen)
                .ok()
                .and_then(|pen| self.pens.get(pen))
                .copied()
                .unwrap_or(patterns::pen(1)),
        }
    }

    /// How lines are drawn. None if they are not.
    fn stroke(&mut self) -> Option<Stroke> {
        let dashes = patterns::dashes(patterns::line(self.line.kind, self.line.own))?;
        let dot = self.dot();
        if self.mode > 2 {
            self.out.lose(How::Approximated);
        }
        let is_round = self.line.ends.contains(&2);
        Some(Stroke {
            paint: Paint::Color(self.color(self.line.ink)),
            width: self.width(self.line.width),
            cap: if is_round && dashes.is_empty() { "round" } else { "butt" },
            join: if is_round { "round" } else { "miter" },
            dashes: dashes.into_iter().map(|len| len * dot).collect(),
        })
    }

    /// The line round an area.
    fn edge(&mut self) -> Option<Stroke> {
        match self.fill.edge {
            Edge::None => None,
            Edge::Line => self.stroke(),
            Edge::Thin => Some(Stroke {
                paint: Paint::Color(self.color(self.fill.ink)),
                width: self.width(0.0),
                dashes: Vec::new(),
                cap: "butt",
                join: "miter",
            }),
        }
    }

    /// With what areas are filled. None if they turn what is there into its opposite.
    fn paint(&mut self) -> Result<Option<Paint>, Error> {
        let Fill { inside, style, own, ink, part, .. } = self.fill;
        let color = self.color(ink);
        let rows = match inside {
            1 => patterns::PLAIN,
            2 | 3 => patterns::rows(inside == 3, style),
            4 => &own,
            _ => patterns::HOLLOW,
        };
        if let Some(part) = part.filter(|_| inside == 2 && style <= 8 && self.mode <= 2) {
            let mixed = [0, 1, 2].map(|at| {
                let (color, paper) = (f64::from(color[at]), f64::from(WHITE[at]));
                (paper + (color - paper) * part).round() as u8
            });
            return Ok(Some(Paint::Color([mixed[0], mixed[1], mixed[2], 255])));
        }
        let (color, dot) = (Paint::Color(color), [self.dot(); 2]);
        let paper = if self.mode <= 1 { Paint::Color(self.color(Ink::Pen(0))) } else { Paint::None };
        match self.mode {
            3 if rows == patterns::PLAIN => return Ok(None),
            3 => self.out.lose(How::Approximated),
            4 => {
                let turned: Vec<u16> = rows.iter().map(|row| !row).collect();
                return self.out.dotted(&turned, [color, paper], dot, [0.0; 2]).map(Some);
            }
            _ => {}
        }
        self.out.dotted(rows, [color, paper], dot, [0.0; 2]).map(Some)
    }

    /// Fills an outline and draws the line round it. What lies within it twice is a hole.
    fn area(&mut self, path: &Path) -> Result<(), Error> {
        match self.paint()? {
            Some(paint) => {
                let edge = self.edge();
                self.out.shape(path, true, paint, edge.as_ref())
            }
            None => self.out.invert(path, true),
        }
    }

    /// The rectangle between the first two points.
    fn rect(&self, record: &Record<'_>) -> Option<Rect> {
        Some(Rect::of(self.plane.at(record.point(0)?), self.plane.at(record.point(1)?)))
    }

    /// The outline or the line through all points, with its curves.
    fn path(&self, record: &Record<'_>, is_closed: bool) -> Path {
        let point = |at: usize| record.point(at).map(|point| self.plane.at(point));
        let mut path = Path::default();
        let mut start = [0.0; 2];
        let mut last = [0.0; 2];
        // A line that ends where it began has no ends.
        let end = |path: &mut Path, start: Point, last: Point, count: usize| {
            if count > 0 && (is_closed || start == last && count > 2) {
                path.close();
            }
        };
        let (mut at, mut from) = (0, 0);
        while let Some(to) = point(at) {
            if at == 0 || record.mark(at) & JUMP != 0 {
                end(&mut path, start, last, at - from);
                path.go(to);
                (start, from) = (to, at);
            } else {
                path.line(to);
            }
            last = to;
            while record.mark(at) & CURVE != 0
                && let (Some(one), Some(two), Some(to)) = (point(at + 1), point(at + 2), point(at + 3))
            {
                path.curve(one, two, to);
                (last, at) = (to, at + 3);
            }
            at += 1;
        }
        end(&mut path, start, last, at - from);
        path
    }

    /// Draws. None if the record is too short.
    fn draw(&mut self, code: i16, record: &Record<'_>) -> Result<Option<()>, Error> {
        match (code, record.kind) {
            (6, _) | (11, 12) => {
                let path = self.path(record, false);
                if let Some(mut stroke) = self.stroke() {
                    if self.line.ends.contains(&1) {
                        stroke.cap = "butt";
                        self.arrows(record, &stroke)?;
                    }
                    self.out.shape(&path, false, Paint::None, Some(&stroke))?;
                }
            }
            (7, _) => {
                for at in 0..record.points.len() {
                    if let Some(point) = record.point(at) {
                        self.mark(self.plane.at(point))?;
                    }
                }
            }
            (9, _) => {
                let path = self.path(record, true);
                match self.fountain.outline.clone() {
                    Some(outline) => self.fill_fountain(outline, &path)?,
                    None => self.area(&path)?,
                }
            }
            (8 | 241, _) | (11, 10 | 11) => return self.text(code, record),
            (114, _) | (11, 1 | 8 | 9) => {
                let Some(rect) = self.rect(record) else { return Ok(None) };
                self.block(code, record.kind, rect)?;
            }
            (_, 2..=7) => {
                let Some(middle) = record.point(0) else { return Ok(None) };
                let radii = match record.kind {
                    2 | 3 => record.point(3).map(|[radius, _]| [radius; 2]),
                    4 => record.point(2).map(|[radius, _]| [radius; 2]),
                    _ => record.point(1).map(|radii| [radii[0], self.plane.apart(radii)[1]]),
                };
                let Some([x, y]) = radii else { return Ok(None) };
                let [left, top] = self.plane.at(middle);
                self.round(record, Rect::of([left - x, top - y], [left + x, top + y]))?;
            }
            // Whether there are curves. What is said of the points tells it as well.
            (_, 13) => {}
            _ => self.out.lose(How::Dropped),
        }
        Ok(Some(()))
    }

    /// A rectangle: filled with nothing round it, filled, with round corners, or only the line of that.
    fn block(&mut self, code: i16, kind: i16, rect: Rect) -> Result<(), Error> {
        // Nothing says how round they are.
        let corner = (self.inch / 8.0).min(rect.width().min(rect.height()) / 4.0);
        match (code, kind) {
            (114, _) => {
                let edge = std::mem::replace(&mut self.fill.edge, Edge::None);
                let done = self.area(&Path::rect(rect));
                self.fill.edge = edge;
                done
            }
            (_, 8) => {
                let stroke = self.stroke();
                self.out.shape(&Path::round(rect, corner, corner), false, Paint::None, stroke.as_ref())
            }
            (_, 9) => self.area(&Path::round(rect, corner, corner)),
            _ => self.area(&Path::rect(rect)),
        }
    }

    /// An oval or a part of one: only its line, or that with the lines to its middle, filled.
    fn round(&mut self, record: &Record<'_>, oval: Rect) -> Result<(), Error> {
        if oval.is_empty() {
            return Ok(());
        }
        if matches!(record.kind, 4 | 5) {
            return self.area(&Path::oval(oval));
        }
        // Tenths of degrees from three o'clock on, against the clock.
        let [from, to] = record.numbers(0).unwrap_or([0, 3600]).map(|angle| f64::from(angle) / 10.0);
        let sweep = (to - from).rem_euclid(360.0);
        let sweep = if sweep == 0.0 { 360.0 } else { sweep };
        let is_filled = matches!(record.kind, 3 | 7);
        let mut path = Path::default();
        if is_filled && sweep < 360.0 {
            path.go(oval.center());
        }
        path.arc(oval, 90.0 - from, -sweep, !is_filled || sweep == 360.0);
        if is_filled {
            path.close();
            return self.area(&path);
        }
        let stroke = self.stroke();
        self.out.shape(&path, false, Paint::None, stroke.as_ref())
    }

    /// The arrows at the ends of a line. How large they are is not told.
    fn arrows(&mut self, record: &Record<'_>, stroke: &Stroke) -> Result<(), Error> {
        let mut points = Vec::with_capacity(record.points.len());
        points.extend(
            (0..record.points.len()).filter_map(|at| record.point(at)).map(|point| self.plane.at(point)),
        );
        let long = 6.0 * self.dot() + 3.0 * stroke.width;
        for (end, which) in self.line.ends.into_iter().enumerate() {
            if end == 1 {
                points.reverse();
            }
            let Some((&tip, others)) = points.split_first().filter(|_| which == 1) else { continue };
            let Some(from) = others.iter().find(|&&point| point != tip) else { continue };
            let (x, y) = (from[0] - tip[0], from[1] - tip[1]);
            let by = long / x.hypot(y);
            let (x, y) = (x * by, y * by);
            let side = |by: f64| [tip[0] + x - y * by, tip[1] + y + x * by];
            self.out.shape(&Path::lines([tip, side(0.4), side(-0.4)], true), false, stroke.paint, None)?;
        }
        Ok(())
    }

    /// A sign at a point: a dot, a plus, a star, a square, a cross or a diamond.
    fn mark(&mut self, [x, y]: Point) -> Result<(), Error> {
        let dot = self.dot();
        let paint = Paint::Color(self.color(self.marker.ink));
        if self.marker.kind == 1 {
            let half = dot / 2.0;
            return self.out.shape(
                &Path::rect(Rect::of([x - half, y - half], [x + half, y + half])),
                false,
                paint,
                None,
            );
        }
        // None is so small that it cannot be told from others.
        let half = (self.marker.height / 2.0).max(4.0 * dot);
        let lines: &[&[Point]] = match self.marker.kind {
            2 => &[&[[-1.0, 0.0], [1.0, 0.0]], &[[0.0, -1.0], [0.0, 1.0]]],
            4 => &[&[[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0]]],
            5 => &[&[[-1.0, -1.0], [1.0, 1.0]], &[[-1.0, 1.0], [1.0, -1.0]]],
            6 => &[&[[-1.0, 0.0], [0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]]],
            _ => &[&[[0.0, -1.0], [0.0, 1.0]], &[[-0.9, -0.5], [0.9, 0.5]], &[[-0.9, 0.5], [0.9, -0.5]]],
        };
        let mut path = Path::default();
        for line in lines {
            let points = line.iter().map(|[right, down]| [x + right * half, y + down * half]);
            path.add(&Path::lines(points, line.len() > 2));
        }
        let stroke =
            Stroke { paint, width: self.width(0.0), dashes: Vec::new(), cap: "square", join: "miter" };
        self.out.shape(&path, false, Paint::None, Some(&stroke))
    }
}
