//! Points, rectangles, outlines and what moves and stretches them.

use std::fmt::Write;

/// Across from the left and down from the top.
pub(crate) type Point = [f64; 2];

/// A rectangle, its left and top never beyond its right and bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rect {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) right: f64,
    pub(crate) bottom: f64,
}

impl Rect {
    /// The one with these two corners, whichever they are.
    pub(crate) fn of(a: Point, b: Point) -> Rect {
        Rect { left: a[0].min(b[0]), top: a[1].min(b[1]), right: a[0].max(b[0]), bottom: a[1].max(b[1]) }
    }

    pub(crate) fn around(points: impl IntoIterator<Item = Point>) -> Option<Rect> {
        points.into_iter().map(|point| Rect::of(point, point)).reduce(Rect::with)
    }

    pub(crate) fn width(&self) -> f64 {
        self.right - self.left
    }

    pub(crate) fn height(&self) -> f64 {
        self.bottom - self.top
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.width() <= 0.0 || self.height() <= 0.0
    }

    pub(crate) fn center(&self) -> Point {
        [(self.left + self.right) / 2.0, (self.top + self.bottom) / 2.0]
    }

    /// Smaller by so much on each side; nothing but its middle if that is too much.
    pub(crate) fn inset(&self, x: f64, y: f64) -> Rect {
        let (x, y) = (x.min(self.width() / 2.0), y.min(self.height() / 2.0));
        Rect { left: self.left + x, top: self.top + y, right: self.right - x, bottom: self.bottom - y }
    }

    /// The one around both.
    pub(crate) fn with(self, other: Rect) -> Rect {
        Rect {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// What both have; empty if there is nothing.
    pub(crate) fn within(self, other: Rect) -> Rect {
        let (left, top) = (self.left.max(other.left), self.top.max(other.top));
        let (right, bottom) = (self.right.min(other.right).max(left), self.bottom.min(other.bottom).max(top));
        Rect { left, top, right, bottom }
    }

    pub(crate) fn holds(&self, other: &Rect) -> bool {
        self.left <= other.left
            && self.top <= other.top
            && self.right >= other.right
            && self.bottom >= other.bottom
    }

    pub(crate) fn corners(&self) -> [Point; 4] {
        [[self.left, self.top], [self.right, self.top], [self.right, self.bottom], [self.left, self.bottom]]
    }
}

/// What moves, stretches and turns, as SVG writes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Matrix(pub(crate) [f64; 6]);

impl Matrix {
    pub(crate) const SAME: Matrix = Matrix([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    pub(crate) fn moving(x: f64, y: f64) -> Matrix {
        Matrix([1.0, 0.0, 0.0, 1.0, x, y])
    }

    pub(crate) fn scaling(x: f64, y: f64) -> Matrix {
        Matrix([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    /// Turns by so many degrees, with the clock where y goes down.
    pub(crate) fn turning(degrees: f64) -> Matrix {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Matrix([cos, sin, -sin, cos, 0.0, 0.0])
    }

    /// This one, and the other after it.
    pub(crate) fn then(self, after: Matrix) -> Matrix {
        let [a, b, c, d, e, f] = self.0;
        let ([p, q], [r, s]) = (after.apart([a, b]), after.apart([c, d]));
        let [x, y] = after.at([e, f]);
        Matrix([p, q, r, s, x, y])
    }

    pub(crate) fn at(&self, [x, y]: Point) -> Point {
        let [dx, dy] = self.apart([x, y]);
        [dx + self.0[4], dy + self.0[5]]
    }

    /// What becomes of a distance.
    pub(crate) fn apart(&self, [x, y]: Point) -> Point {
        let [a, b, c, d, ..] = self.0;
        [a * x + c * y, b * x + d * y]
    }

    /// How much larger things become, about.
    pub(crate) fn scale(&self) -> f64 {
        let [a, b, c, d, ..] = self.0;
        (a * d - b * c).abs().sqrt()
    }

    /// The one that puts `from` where `to` is.
    pub(crate) fn fitting(from: Rect, to: Rect) -> Matrix {
        let (x, y) = (to.width() / from.width(), to.height() / from.height());
        Matrix([x, 0.0, 0.0, y, to.left - from.left * x, to.top - from.top * y])
    }

    pub(crate) fn is_sane(&self) -> bool {
        self.0.iter().all(|n| n.is_finite())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Move(Point),
    Line(Point),
    Curve([Point; 3]),
    Close,
}

/// An outline.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Path(Vec<Step>);

impl Path {
    pub(crate) fn go(&mut self, to: Point) {
        self.0.push(Step::Move(to));
    }

    pub(crate) fn line(&mut self, to: Point) {
        self.0.push(Step::Line(to));
    }

    pub(crate) fn curve(&mut self, one: Point, two: Point, to: Point) {
        self.0.push(Step::Curve([one, two, to]));
    }

    pub(crate) fn close(&mut self) {
        self.0.push(Step::Close);
    }

    /// Straight lines from point to point.
    pub(crate) fn lines(points: impl IntoIterator<Item = Point>, is_closed: bool) -> Path {
        let mut path = Path::default();
        for (at, point) in points.into_iter().enumerate() {
            if at == 0 { path.go(point) } else { path.line(point) }
        }
        if is_closed && !path.0.is_empty() {
            path.close();
        }
        path
    }

    pub(crate) fn rect(rect: Rect) -> Path {
        Path::lines(rect.corners(), true)
    }

    pub(crate) fn oval(rect: Rect) -> Path {
        let mut path = Path::default();
        path.arc(rect, 0.0, 360.0, true);
        path.close();
        path
    }

    /// A rectangle whose corners are quarters of an oval, `x` and `y` half as wide and high as that is.
    pub(crate) fn round(rect: Rect, x: f64, y: f64) -> Path {
        let (x, y) = (x.clamp(0.0, rect.width() / 2.0), y.clamp(0.0, rect.height() / 2.0));
        if x == 0.0 || y == 0.0 {
            return Path::rect(rect);
        }
        let mut path = Path::default();
        let Rect { left, top, right, bottom } = rect;
        let corner = |a: Point, start: f64, path: &mut Path, is_first: bool| {
            path.arc(Rect::of(a, [a[0] + 2.0 * x, a[1] + 2.0 * y]), start, 90.0, is_first);
        };
        corner([right - 2.0 * x, top], 0.0, &mut path, true);
        corner([right - 2.0 * x, bottom - 2.0 * y], 90.0, &mut path, false);
        corner([left, bottom - 2.0 * y], 180.0, &mut path, false);
        corner([left, top], 270.0, &mut path, false);
        path.close();
        path
    }

    /// A part of an oval, from `start` degrees after twelve o'clock and `sweep` degrees on, with the clock. A quarter of an oval is
    /// one curve. The degrees are those of a circle that was stretched into the oval.
    pub(crate) fn arc(&mut self, oval: Rect, start: f64, sweep: f64, goes_there: bool) {
        let ([x, y], [rx, ry]) = (oval.center(), [oval.width() / 2.0, oval.height() / 2.0]);
        let sweep = sweep.clamp(-360.0, 360.0);
        let pieces = (sweep.abs() / 90.0 - 1e-9).ceil().max(1.0);
        let each = (sweep / pieces).to_radians();
        let reach = 4.0 / 3.0 * (each / 4.0).tan();
        let mut at = start.to_radians();
        let place = |sin: f64, cos: f64| [x + rx * sin, y - ry * cos];
        let (sin, cos) = at.sin_cos();
        if goes_there {
            self.go(place(sin, cos));
        } else {
            self.line(place(sin, cos));
        }
        for _ in 0..pieces as usize {
            let ((sin, cos), (sin2, cos2)) = (at.sin_cos(), (at + each).sin_cos());
            let one = place(sin + reach * cos, cos - reach * sin);
            let two = place(sin2 - reach * cos2, cos2 + reach * sin2);
            self.curve(one, two, place(sin2, cos2));
            at += each;
        }
    }

    pub(crate) fn add(&mut self, other: &Path) {
        self.0.extend_from_slice(&other.0);
    }

    pub(crate) fn through(mut self, matrix: &Matrix) -> Path {
        for step in &mut self.0 {
            match step {
                Step::Move(point) | Step::Line(point) => *point = matrix.at(*point),
                Step::Curve(points) => points.iter_mut().for_each(|point| *point = matrix.at(*point)),
                Step::Close => {}
            }
        }
        self
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    /// The rectangle around all its points.
    pub(crate) fn bounds(&self) -> Option<Rect> {
        Rect::around(
            self.0
                .iter()
                .flat_map(|step| match step {
                    Step::Move(point) | Step::Line(point) => std::slice::from_ref(point),
                    Step::Curve(points) => &points[..],
                    Step::Close => &[],
                })
                .copied(),
        )
    }

    /// As SVG writes it.
    pub(crate) fn write(&self, out: &mut String) {
        let mut last = ' ';
        for step in &self.0 {
            let (letter, points) = match step {
                Step::Move(point) => ('M', std::slice::from_ref(point)),
                Step::Line(point) => ('L', std::slice::from_ref(point)),
                Step::Curve(points) => ('C', &points[..]),
                Step::Close => ('Z', &[][..]),
            };
            if letter != last {
                out.push(letter);
            } else {
                out.push(' ');
            }
            for (at, [x, y]) in points.iter().enumerate() {
                out.push_str(if at == 0 { "" } else { " " });
                number(out, *x);
                out.push(' ');
                number(out, *y);
            }
            last = letter;
        }
    }
}

/// Writes a number with no more than three digits after the point.
pub(crate) fn number(out: &mut String, n: f64) {
    precise(out, n, 3);
}

/// Writes a number with no more than so many digits after the point.
pub(crate) fn precise(out: &mut String, n: f64, digits: usize) {
    let start = out.len();
    let n = if n.is_finite() { n.clamp(-1e9, 1e9) } else { 0.0 };
    let _ = write!(out, "{n:.digits$}");
    if digits > 0 {
        out.truncate(start + out[start..].trim_end_matches('0').trim_end_matches('.').len());
    }
    if &out[start..] == "-0" {
        out.truncate(start);
        out.push('0');
    }
}

/// The outline of an area that is told by rows: at each height, from the top, the places where it begins or ends compared with the
/// row above. None if it does not close.
pub(crate) fn outline(rows: &[(i32, Vec<i32>)]) -> Option<Path> {
    let mut points: Vec<[i32; 2]> = Vec::new();
    for (y, row) in rows {
        let mut row = row.clone();
        row.sort_unstable();
        if row.len() % 2 != 0 {
            return None;
        }
        // Twice at the same place is nothing.
        let start = points.len();
        for x in row {
            if points[start..].last() == Some(&[x, *y]) {
                points.pop();
            } else {
                points.push([x, *y]);
            }
        }
    }
    // The points of a row are the ends of its lines across, two by two, and those of a column of its lines down.
    let mut columns: Vec<usize> = (0..points.len()).collect();
    columns.sort_by_key(|&at| points[at]);
    let mut below = vec![0; points.len()];
    for pair in columns.chunks(2) {
        let [a, b] = *pair else { return None };
        if points[a][0] != points[b][0] {
            return None;
        }
        (below[a], below[b]) = (b, a);
    }
    let mut is_done = vec![false; points.len()];
    let mut path = Path::default();
    for start in 0..points.len() {
        if is_done[start] {
            continue;
        }
        let mut at = start;
        let mut corners = Vec::new();
        while !is_done[at] {
            let beside = at ^ 1;
            (is_done[at], is_done[beside]) = (true, true);
            corners.extend([at, beside].map(|at| points[at].map(f64::from)));
            at = below[beside];
        }
        path.add(&Path::lines(corners, true));
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(path: &Path) -> String {
        let mut out = String::new();
        path.write(&mut out);
        out
    }

    #[test]
    fn numbers_are_short() {
        let of = |n| {
            let mut out = String::new();
            number(&mut out, n);
            out
        };
        assert_eq!(
            [0.0, -0.0001, 1.5, 100.0, -2.0004, 1.0 / 3.0, f64::NAN].map(of),
            ["0", "0", "1.5", "100", "-2", "0.333", "0"]
        );
    }

    #[test]
    fn an_oval_is_four_curves() {
        let path = Path::oval(Rect::of([0.0, 0.0], [20.0, 10.0]));
        assert_eq!(text(&path).matches('C').count(), 1);
        assert_eq!(path.len(), 6);
        assert!(text(&path).starts_with("M10 0C15.523 0 20 2.239 20 5 "), "{}", text(&path));
        assert_eq!(path.bounds(), Some(Rect::of([0.0, 0.0], [20.0, 10.0])));
    }

    #[test]
    fn rows_become_an_outline() {
        // An L: two wide at the top, four at the bottom.
        let rows = [(0, vec![0, 2]), (3, vec![2, 4]), (5, vec![0, 4])];
        assert_eq!(text(&outline(&rows).unwrap()), "M0 0L2 0 2 3 4 3 4 5 0 5Z");
        // A square with a hole is two.
        let rows = [(0, vec![0, 9]), (3, vec![3, 6]), (6, vec![3, 6]), (9, vec![0, 9])];
        assert_eq!(text(&outline(&rows).unwrap()), "M0 0L9 0 9 9 0 9ZM3 3L6 3 6 6 3 6Z");
        assert_eq!(outline(&[(0, vec![0, 2])]), None);
        assert_eq!(outline(&[(0, vec![0, 2, 3])]), None);
        assert_eq!(outline(&[(0, vec![0, 2]), (1, vec![0, 3])]), None);
    }

    #[test]
    fn one_after_the_other() {
        let matrix = Matrix::scaling(2.0, 3.0).then(Matrix::moving(1.0, 1.0));
        assert_eq!(matrix.at([1.0, 1.0]), [3.0, 4.0]);
        let [x, y] = Matrix::turning(90.0).at([1.0, 0.0]);
        assert!(x.abs() < 1e-9 && (y - 1.0).abs() < 1e-9);
        let fit = Matrix::fitting(Rect::of([1.0, 1.0], [3.0, 2.0]), Rect::of([0.0, 0.0], [4.0, 4.0]));
        assert_eq!((fit.at([1.0, 1.0]), fit.at([3.0, 2.0])), ([0.0, 0.0], [4.0, 4.0]));
    }
}
