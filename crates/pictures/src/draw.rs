//! What a picture shows, one thing over the other, and the file that it becomes: SVG (W3C, Scalable Vector Graphics 1.1), or PNG
//! if there is nothing in it but bitmaps on one grid.

use std::collections::HashMap;
use std::rc::Rc;

use docmeleon_core::{Budget, Error, How, Length, Losses, Place, What};

use crate::image::{BLACK, CLEAR, Dot, Dots, Image, WHITE};
use crate::shape::{Matrix, Path, Point, Rect, number, precise};
use crate::{Converted, Form, png};

/// With what something is filled or drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Paint {
    None,
    Color(Dot),
    /// A pattern or a gradient that [`Drawing`] made.
    Made(usize),
}

/// How lines are drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stroke {
    pub(crate) paint: Paint,
    pub(crate) width: f64,
    /// Lengths of what is drawn and what is not, by turns; none for an unbroken line.
    pub(crate) dashes: Vec<f64>,
    /// `butt`, `round` or `square`.
    pub(crate) cap: &'static str,
    /// `miter`, `round` or `bevel`.
    pub(crate) join: &'static str,
}

/// How a bitmap goes over what is below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Blend {
    /// Over it.
    Over,
    /// White turns what is below into its opposite, black leaves it.
    Invert,
    /// White leaves what is below, black is black.
    Darken,
}

/// What of the picture may be drawn on.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Clip {
    pub(crate) rect: Option<Rect>,
    /// Within all of these too; a hole in one is a part that lies within it twice.
    pub(crate) paths: Vec<Rc<Path>>,
}

impl Clip {
    pub(crate) fn and_rect(&mut self, rect: Rect) {
        self.rect = Some(self.rect.map_or(rect, |known| known.within(rect)));
    }
}

/// Text on one line.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Text<'a> {
    pub(crate) runs: &'a [Run],
    /// Where it begins, ends or has its middle, on its baseline, if `matrix` changes nothing.
    pub(crate) at: Point,
    /// What moves and turns it.
    pub(crate) matrix: Matrix,
    /// `start`, `middle` or `end`.
    pub(crate) anchor: &'static str,
    /// How long it is, if that is known.
    pub(crate) length: Option<f64>,
}

/// A stretch of text that looks the same.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Run {
    pub(crate) text: String,
    pub(crate) looks: Looks,
}

/// How text looks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Looks {
    pub(crate) font: String,
    pub(crate) size: f64,
    pub(crate) fill: Paint,
    /// For letters that are only an outline.
    pub(crate) outline: Option<Stroke>,
    pub(crate) is_bold: bool,
    pub(crate) is_italic: bool,
    pub(crate) is_underlined: bool,
    pub(crate) is_struck: bool,
    /// Room between letters, and besides that between words.
    pub(crate) letter_space: f64,
    pub(crate) word_space: f64,
}

impl Looks {
    /// Plain black letters.
    pub(crate) fn plain(font: &str, size: f64) -> Looks {
        Looks {
            font: font.to_owned(),
            size,
            fill: Paint::Color(BLACK),
            outline: None,
            is_bold: false,
            is_italic: false,
            is_underlined: false,
            is_struck: false,
            letter_space: 0.0,
            word_space: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
struct Placed {
    image: Image,
    /// Where a dot of it comes.
    matrix: Matrix,
    blend: Blend,
    clip: Clip,
}

#[derive(Clone, Debug)]
enum Item {
    /// SVG, and the number of its clip.
    Markup(String, Option<usize>),
    Image(Box<Placed>),
}

/// The picture while it is read.
#[derive(Debug)]
pub(crate) struct Drawing {
    /// What of it shows. It is empty until the reader knows it, and then what was drawn decides.
    pub(crate) frame: Rect,
    /// How many of its units go in an inch, if it says so.
    pub(crate) per_inch: Option<[f64; 2]>,
    pub(crate) budget: Budget,
    losses: Losses,
    clip: Clip,
    /// The number of that, once something was drawn in it.
    clip_number: Option<Option<usize>>,
    /// Patterns, gradients and clips: what they are after their name, by number.
    made: Vec<Made>,
    known: HashMap<String, usize>,
    items: Vec<Item>,
    drawn: Option<Rect>,
}

#[derive(Debug)]
struct Made {
    element: &'static str,
    markup: String,
}

/// How long the text of one thing may become before the next begins, for whoever has to pay for it.
const PIECE: usize = 1 << 16;
/// A place on the grid of a bitmap may be off by so much of a dot.
const NEARLY: f64 = 0.02;

impl Drawing {
    pub(crate) fn new(budget: Budget) -> Drawing {
        Drawing {
            frame: Rect::default(),
            per_inch: None,
            budget,
            losses: Losses::new(),
            clip: Clip::default(),
            clip_number: None,
            made: Vec::new(),
            known: HashMap::new(),
            items: Vec::new(),
            drawn: None,
        }
    }

    /// Counts something that is not in the picture, or not as it was.
    pub(crate) fn lose(&mut self, how: How) {
        self.losses.add(What::Picture, how, Place::Document);
    }

    /// Counts a part that is damaged.
    pub(crate) fn damage(&mut self) {
        self.losses.add(What::Damage, How::Dropped, Place::Document);
    }

    /// From here on only what is within this shows.
    pub(crate) fn set_clip(&mut self, mut clip: Clip) {
        clip.rect = clip.rect.filter(|rect| self.frame.is_empty() || !rect.holds(&self.frame));
        if clip != self.clip {
            self.clip = clip;
            self.clip_number = None;
        }
    }

    pub(crate) fn clip(&self) -> &Clip {
        &self.clip
    }

    /// Pays for so much text.
    fn pay(&mut self, bytes: usize) -> Result<(), Error> {
        self.budget.memory(bytes)?;
        self.budget.work(bytes)
    }

    /// Makes something that others name, or finds it if it is there already.
    fn make(&mut self, element: &'static str, markup: String) -> Result<usize, Error> {
        if let Some(&number) = self.known.get(&markup) {
            return Ok(number);
        }
        self.pay(2 * markup.len())?;
        self.made.push(Made { element, markup: markup.clone() });
        self.known.insert(markup, self.made.len());
        Ok(self.made.len())
    }

    /// The number of the clip that is set, if there is one.
    fn clip_number(&mut self) -> Result<Option<usize>, Error> {
        if let Some(number) = self.clip_number {
            return Ok(number);
        }
        let mut last = None;
        let rect = self.clip.rect.map(|rect| Rc::new(Path::rect(rect)));
        for path in rect.into_iter().chain(self.clip.paths.clone()) {
            let mut markup = String::new();
            if let Some(last) = last {
                markup.push_str(&format!(" clip-path=\"url(#m{last})\""));
            }
            markup.push_str("><path clip-rule=\"evenodd\" d=\"");
            path.write(&mut markup);
            markup.push_str("\"/>");
            last = Some(self.make("clipPath", markup)?);
        }
        self.clip_number = Some(last);
        Ok(last)
    }

    /// Remembers what is drawn on, for what turns that round.
    fn draw_on(&mut self, bounds: Rect) {
        self.drawn = Some(self.drawn.map_or(bounds, |drawn| drawn.with(bounds)));
    }

    /// What was drawn on so far, about.
    pub(crate) fn drawn(&self) -> Option<Rect> {
        self.drawn
    }

    /// Whether nothing was drawn there yet.
    pub(crate) fn is_blank(&self, bounds: Rect) -> bool {
        self.drawn.is_none_or(|drawn| {
            let both = drawn.within(bounds);
            both.is_empty()
        })
    }

    fn markup(&mut self, markup: &str) -> Result<(), Error> {
        self.pay(markup.len())?;
        let clip = self.clip_number()?;
        match self.items.last_mut() {
            Some(Item::Markup(text, known)) if *known == clip && text.len() < PIECE => text.push_str(markup),
            _ => {
                self.budget.memory(size_of::<Item>())?;
                self.items.push(Item::Markup(markup.to_owned(), clip));
            }
        }
        Ok(())
    }

    /// Fills an outline and draws its line. With `even`, what lies within it twice is a hole.
    pub(crate) fn shape(
        &mut self,
        path: &Path,
        even: bool,
        fill: Paint,
        stroke: Option<&Stroke>,
    ) -> Result<(), Error> {
        let stroke = stroke.filter(|stroke| stroke.paint != Paint::None);
        let Some(bounds) = path.bounds().filter(|_| fill != Paint::None || stroke.is_some()) else {
            return Ok(());
        };
        self.budget.work(path.len())?;
        let mut out = String::from("<path");
        paint(&mut out, "fill", fill);
        if even && fill != Paint::None {
            out.push_str(" fill-rule=\"evenodd\"");
        }
        if let Some(stroke) = stroke {
            write_stroke(&mut out, stroke);
        }
        out.push_str(" d=\"");
        path.write(&mut out);
        out.push_str("\"/>");
        let half = stroke.map_or(0.0, |stroke| stroke.width / 2.0);
        self.draw_on(Rect {
            left: bounds.left - half,
            top: bounds.top - half,
            right: bounds.right + half,
            bottom: bounds.bottom + half,
        });
        self.markup(&out)
    }

    /// Turns what is within an outline into its opposite.
    pub(crate) fn invert(&mut self, path: &Path, even: bool) -> Result<(), Error> {
        let Some(bounds) = path.bounds() else { return Ok(()) };
        if self.is_blank(bounds) {
            return self.shape(path, even, Paint::Color(BLACK), None);
        }
        self.lose(How::Approximated);
        let mut out = String::from("<path fill=\"#fff\" style=\"mix-blend-mode:difference\" d=\"");
        path.write(&mut out);
        out.push_str(if even { "\" fill-rule=\"evenodd\"/>" } else { "\"/>" });
        self.markup(&out)
    }

    /// Puts a bitmap over it, each of its dots where `matrix` says.
    pub(crate) fn image(&mut self, mut image: Image, mut matrix: Matrix, blend: Blend) -> Result<(), Error> {
        let (width, height) = (image.width as f64, image.height as f64);
        if width == 0.0 || height == 0.0 || !matrix.is_sane() || matrix.scale() == 0.0 {
            return Ok(());
        }
        // One that is turned over is the same as one whose dots are.
        let [a, b, c, d, e, f] = matrix.0;
        if b == 0.0 && c == 0.0 && (a < 0.0 || d < 0.0) && !matches!(image.dots, Dots::Jpeg(_)) {
            image.turn(a < 0.0, d < 0.0);
            let (e, f) = (if a < 0.0 { e + a * width } else { e }, if d < 0.0 { f + d * height } else { f });
            matrix = Matrix([a.abs(), 0.0, 0.0, d.abs(), e, f]);
        }
        let bounds = bounds_of(&image, &matrix);
        let is_blank = self.is_blank(bounds);
        self.draw_on(bounds);
        let blend = match blend {
            Blend::Invert if is_blank => {
                image.map(|[r, g, b, a]| [!r, !g, !b, a]);
                Blend::Over
            }
            Blend::Darken if is_blank => Blend::Over,
            _ => blend,
        };
        let clip = self.clip.clone();
        if let Some(Item::Image(last)) = self.items.last_mut()
            && blend == Blend::Over
            && last.blend == Blend::Over
            && last.clip == clip
            && continues(last, &image, &matrix)
        {
            self.budget.memory(4 * image.width * image.height)?;
            join(&mut last.image, image);
            return Ok(());
        }
        self.budget.memory(size_of::<Item>() + size_of::<Placed>())?;
        self.items.push(Item::Image(Box::new(Placed { image, matrix, blend, clip })));
        Ok(())
    }

    /// Takes back the bitmap that was put there last, if it is one that darkens and is as large and in the same place: a mask for the
    /// one that comes now.
    pub(crate) fn take_mask(&mut self, [width, height]: [usize; 2], place: Rect) -> Option<Image> {
        let Some(Item::Image(last)) = self.items.last() else { return None };
        let bounds = bounds_of(&last.image, &last.matrix);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-3 * (1.0 + place.width().max(place.height()));
        let is_one = last.is_mask()
            && (last.image.width, last.image.height) == (width, height)
            && last.clip == self.clip
            && near(bounds.left, place.left)
            && near(bounds.top, place.top)
            && near(bounds.right, place.right)
            && near(bounds.bottom, place.bottom);
        match self.items.pop_if(|_| is_one)? {
            Item::Image(mask) => Some(mask.image),
            Item::Markup(..) => None,
        }
    }

    pub(crate) fn text(&mut self, text: &Text<'_>) -> Result<(), Error> {
        let size = text.runs.iter().map(|run| run.looks.size).fold(0.0, f64::max);
        if text.runs.iter().all(|run| run.text.trim().is_empty()) || !text.matrix.is_sane() || size <= 0.0 {
            return Ok(());
        }
        let mut out = String::from("<text x=\"");
        number(&mut out, text.at[0]);
        out.push_str("\" y=\"");
        number(&mut out, text.at[1]);
        out.push('"');
        write_matrix(&mut out, &text.matrix);
        if text.anchor != "start" {
            out.push_str(&format!(" text-anchor=\"{}\"", text.anchor));
        }
        if let Some(length) = text.length.filter(|&length| length > 0.0) {
            attribute(&mut out, "textLength", length);
            out.push_str(" lengthAdjust=\"spacingAndGlyphs\"");
        }
        let mut count = 0.0;
        if let [run] = text.runs {
            write_looks(&mut out, &run.looks);
            out.push_str(" xml:space=\"preserve\">");
            escape(&mut out, &run.text);
            count = run.text.chars().count() as f64 * run.looks.size;
        } else {
            out.push_str(" xml:space=\"preserve\">");
            for run in text.runs {
                out.push_str("<tspan");
                write_looks(&mut out, &run.looks);
                out.push('>');
                escape(&mut out, &run.text);
                out.push_str("</tspan>");
                count += run.text.chars().count() as f64 * run.looks.size;
            }
        }
        out.push_str("</text>");
        // About where it is: letters are half as wide as high.
        let length = text.length.unwrap_or(count / 2.0);
        let left = text.at[0]
            - match text.anchor {
                "middle" => length / 2.0,
                "end" => length,
                _ => 0.0,
            };
        let place = Rect::of([left, text.at[1] - size], [left + length, text.at[1] + size / 4.0]);
        if let Some(bounds) = Rect::around(place.corners().map(|corner| text.matrix.at(corner))) {
            self.draw_on(bounds);
        }
        self.markup(&out)
    }

    /// A pattern of dots, `dot` wide and high, laid from `from` on. Rows from the top, the highest bit at the left, each with as many
    /// dots as there are rows.
    pub(crate) fn dotted(
        &mut self,
        bits: &[u16],
        [on, off]: [Paint; 2],
        dot: [f64; 2],
        from: Point,
    ) -> Result<Paint, Error> {
        let (Paint::Color(on), off) = (on, off) else { return Ok(on) };
        let side = bits.len().clamp(1, 16);
        let whole = u16::MAX << (16 - side);
        if bits.iter().all(|&row| row == whole) {
            return Ok(Paint::Color(on));
        }
        if bits.iter().all(|&row| row == 0) {
            return Ok(off);
        }
        let mut path = Path::default();
        for (y, &row) in bits.iter().enumerate() {
            let mut x = 0;
            while x < side {
                let len = (row << x).leading_ones() as usize;
                if len > 0 {
                    let place = |x: usize, y: usize| [x as f64 * dot[0], y as f64 * dot[1]];
                    path.add(&Path::rect(Rect::of(place(x, y), place(x + len, y + 1))));
                }
                x += len.max(1);
            }
        }
        let side = side as f64;
        let mut inner = String::new();
        if let Paint::Color(_) = off {
            inner.push_str("<path");
            paint(&mut inner, "fill", off);
            inner.push_str(" d=\"");
            Path::rect(Rect::of([0.0; 2], [side * dot[0], side * dot[1]])).write(&mut inner);
            inner.push_str("\"/>");
        }
        inner.push_str("<path");
        paint(&mut inner, "fill", Paint::Color(on));
        inner.push_str(" d=\"");
        path.write(&mut inner);
        inner.push_str("\"/>");
        self.pattern([side * dot[0], side * dot[1]], from, &inner)
    }

    /// Lines across a tile of this size.
    pub(crate) fn hatched(
        &mut self,
        side: f64,
        lines: &[[Point; 2]],
        width: f64,
        [line, below]: [Paint; 2],
    ) -> Result<Paint, Error> {
        let mut inner = String::new();
        if let Paint::Color(_) = below {
            inner.push_str("<path");
            paint(&mut inner, "fill", below);
            inner.push_str(" d=\"");
            Path::rect(Rect::of([0.0, 0.0], [side, side])).write(&mut inner);
            inner.push_str("\"/>");
        }
        inner.push_str("<path fill=\"none\"");
        paint(&mut inner, "stroke", line);
        attribute(&mut inner, "stroke-width", width);
        inner.push_str(" d=\"");
        for line in lines {
            Path::lines(line.map(|[x, y]| [x * side, y * side]), false).write(&mut inner);
        }
        inner.push_str("\"/>");
        self.pattern([side, side], [0.0, 0.0], &inner)
    }

    /// A bitmap again and again, each dot of it `dot` wide and high.
    pub(crate) fn tiled(&mut self, image: &Image, dot: [f64; 2], from: Point) -> Result<Paint, Error> {
        let size = [image.width as f64 * dot[0], image.height as f64 * dot[1]];
        let mut inner = String::new();
        self.write_image(&mut inner, image, &Matrix::scaling(dot[0], dot[1]), Blend::Over)?;
        self.pattern(size, from, &inner)
    }

    fn pattern(&mut self, size: [f64; 2], from: Point, inner: &str) -> Result<Paint, Error> {
        let mut out = String::from(" patternUnits=\"userSpaceOnUse\"");
        for (name, n) in [("x", from[0]), ("y", from[1])] {
            if n != 0.0 {
                attribute(&mut out, name, n);
            }
        }
        attribute(&mut out, "width", size[0]);
        attribute(&mut out, "height", size[1]);
        out.push('>');
        out.push_str(inner);
        self.make("pattern", out).map(Paint::Made)
    }

    /// Colours that go over into each other: from one point to another, or from the first outwards until the second. `stops` are the
    /// colours with how far each is, from 0 to 1.
    pub(crate) fn gradient(
        &mut self,
        is_round: bool,
        [from, to]: [Point; 2],
        stops: &[(f64, Dot)],
    ) -> Result<Paint, Error> {
        let mut out = String::from(" gradientUnits=\"userSpaceOnUse\"");
        if is_round {
            let radius = (to[0] - from[0]).hypot(to[1] - from[1]);
            for (name, n) in [("cx", from[0]), ("cy", from[1]), ("r", radius)] {
                attribute(&mut out, name, n);
            }
        } else {
            for (name, n) in [("x1", from[0]), ("y1", from[1]), ("x2", to[0]), ("y2", to[1])] {
                attribute(&mut out, name, n);
            }
        }
        out.push('>');
        for &(at, color) in stops {
            out.push_str("<stop");
            attribute(&mut out, "offset", at);
            paint(&mut out, "stop", Paint::Color(color));
            out.push_str("/>");
        }
        self.make(if is_round { "radialGradient" } else { "linearGradient" }, out).map(Paint::Made)
    }

    fn write_image(
        &mut self,
        out: &mut String,
        image: &Image,
        matrix: &Matrix,
        blend: Blend,
    ) -> Result<(), Error> {
        self.budget.memory(image.width * image.height)?;
        let mut image = image.clone();
        image.tidy();
        let file = png::file(&image, None);
        self.pay(4 * file.len())?;
        out.push_str("<image");
        let [a, b, c, d, e, f] = matrix.0;
        let (width, height) = (image.width as f64, image.height as f64);
        if b == 0.0 && c == 0.0 && a > 0.0 && d > 0.0 {
            for (name, n) in [("x", e), ("y", f), ("width", width * a), ("height", height * d)] {
                attribute(out, name, n);
            }
        } else {
            attribute(out, "width", width);
            attribute(out, "height", height);
            write_matrix(out, matrix);
        }
        out.push_str(" preserveAspectRatio=\"none\"");
        out.push_str(match blend {
            Blend::Over => "",
            Blend::Invert => " style=\"mix-blend-mode:difference\"",
            Blend::Darken => " style=\"mix-blend-mode:multiply\"",
        });
        let kind = if matches!(image.dots, Dots::Jpeg(_)) { "jpeg" } else { "png" };
        out.push_str(&format!(" xlink:href=\"data:image/{kind};base64,"));
        base64(out, &file);
        out.push_str("\"/>");
        Ok(())
    }

    /// The bitmap that the picture is, if it is nothing else.
    fn flat(&mut self) -> Result<Option<Image>, Error> {
        let mut placed = Vec::with_capacity(self.items.len());
        for item in &self.items {
            match item {
                Item::Image(image) if image.clip.paths.is_empty() => placed.push(&**image),
                _ => return Ok(None),
            }
        }
        let Some(first) = placed.first() else { return Ok(None) };
        let [across, b, c, down, ..] = first.matrix.0;
        if b != 0.0 || c != 0.0 || across <= 0.0 || down <= 0.0 {
            return Ok(None);
        }
        let frame = self.frame;
        if let [one] = placed[..] {
            let place = bounds_of(&one.image, &one.matrix);
            let near = |a: f64, b: f64, dot: f64| (a - b).abs() <= dot / 2.0;
            if one.clip.rect.is_none()
                && near(place.left, frame.left, across)
                && near(place.right, frame.right, across)
                && near(place.top, frame.top, down)
                && near(place.bottom, frame.bottom, down)
            {
                return Ok(match self.items.pop() {
                    Some(Item::Image(one)) => Some(one.image),
                    _ => None,
                });
            }
        }
        // All on one grid that begins at the frame's corner.
        let on_grid = |x: f64, y: f64| {
            let [x, y] = [(x - frame.left) / across, (y - frame.top) / down];
            let is_there = (x - x.round()).abs() < NEARLY && (y - y.round()).abs() < NEARLY;
            (is_there && x.abs() < 1e6 && y.abs() < 1e6).then(|| [x.round() as i64, y.round() as i64])
        };
        let Some([width, height]) = on_grid(frame.right, frame.bottom) else { return Ok(None) };
        let (width, height) = (width.max(0) as usize, height.max(0) as usize);
        let has: usize = placed.iter().map(|one| one.image.width * one.image.height).sum();
        if width == 0 || height == 0 || width * height > has.saturating_mul(4) + 4096 {
            return Ok(None);
        }
        let mut parts = Vec::with_capacity(placed.len());
        for one in placed {
            let [a, b, c, d, e, f] = one.matrix.0;
            let same = |a: f64, b: f64| (a - b).abs() * 1e4 < b;
            if matches!(one.image.dots, Dots::Jpeg(_))
                || [b, c] != [0.0, 0.0]
                || !same(a, across)
                || !same(d, down)
            {
                return Ok(None);
            }
            let Some(start) = on_grid(e, f) else { return Ok(None) };
            let shown = one.clip.rect.unwrap_or(frame).within(frame);
            let (Some(from), Some(to)) = (on_grid(shown.left, shown.top), on_grid(shown.right, shown.bottom))
            else {
                return Ok(None);
            };
            parts.push((one, start, [from, to]));
        }
        let mut out = Image::full(width, height, &mut self.budget)?;
        let Dots::Full(dots) = &mut out.dots else { return Ok(None) };
        for (one, [left, top], [from, to]) in parts {
            self.budget.work(one.image.width * one.image.height)?;
            for y in 0..one.image.height {
                let to_y = y as i64 + top;
                if to_y < from[1] || to_y >= to[1] {
                    continue;
                }
                for x in 0..one.image.width {
                    let to_x = x as i64 + left;
                    if to_x >= from[0] && to_x < to[0] {
                        let at = to_y as usize * width + to_x as usize;
                        dots[at] = blended(dots[at], one.image.dot(x, y), one.blend);
                    }
                }
            }
        }
        Ok(Some(out.fewer()))
    }

    /// The file.
    pub(crate) fn finish(&mut self) -> Result<(Converted, Losses), Error> {
        if self.frame.is_empty() {
            self.frame = self.drawn.filter(|drawn| !drawn.is_empty()).unwrap_or(Rect::of([0.0; 2], [1.0; 2]));
        }
        let points = self
            .per_inch
            .map(|[x, y]| [self.frame.width() / x * 72.0, self.frame.height() / y * 72.0])
            .filter(|size| size.iter().all(|&side| side > 0.0 && side < 1e6));
        let size = points.map(|size| {
            let [width, height] = size.map(|side| Length::from_smallest((side * 12700.0).round() as i64));
            (width, height)
        });
        // Black and white that darkens, or turns round what is below, needs no more than a hole where it does nothing.
        for item in &mut self.items {
            if let Item::Image(placed) = item {
                placed.simplify();
            }
        }
        if let Some(mut image) = self.flat()? {
            image.tidy();
            let form = if matches!(image.dots, Dots::Jpeg(_)) { Form::Jpeg } else { Form::Png };
            self.budget.memory(image.width * image.height)?;
            return Ok((
                Converted { form, data: png::file(&image, points), size },
                std::mem::take(&mut self.losses),
            ));
        }
        let mut out = String::from(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"",
        );
        if let Some([width, height]) = points {
            for (name, side) in [("width", width), ("height", height)] {
                out.push_str(&format!(" {name}=\""));
                number(&mut out, side);
                out.push_str("pt\"");
            }
        }
        out.push_str(" viewBox=\"");
        for (at, n) in
            [self.frame.left, self.frame.top, self.frame.width(), self.frame.height()].into_iter().enumerate()
        {
            out.push_str(if at == 0 { "" } else { " " });
            number(&mut out, n);
        }
        // Whoever shows it decides on its size, as with the picture that it was.
        out.push_str("\" preserveAspectRatio=\"none\">");
        let mut body = String::new();
        for item in std::mem::take(&mut self.items) {
            let clip = match &item {
                Item::Markup(_, clip) => *clip,
                Item::Image(placed) => {
                    self.clip = placed.clip.clone();
                    self.clip_number = None;
                    self.clip_number()?
                }
            };
            if let Some(clip) = clip {
                body.push_str(&format!("<g clip-path=\"url(#m{clip})\">"));
            }
            match item {
                Item::Markup(markup, _) => {
                    self.budget.memory(markup.len())?;
                    body.push_str(&markup);
                }
                Item::Image(placed) => {
                    self.write_image(&mut body, &placed.image, &placed.matrix, placed.blend)?;
                }
            }
            if clip.is_some() {
                body.push_str("</g>");
            }
        }
        if !self.made.is_empty() {
            out.push_str("<defs>");
            for (at, Made { element, markup }) in self.made.iter().enumerate() {
                out.push_str(&format!("<{element} id=\"m{}\"{markup}</{element}>", at + 1));
            }
            out.push_str("</defs>");
        }
        self.pay(body.len() + out.len())?;
        out.push_str(&body);
        out.push_str("</svg>\n");
        Ok((Converted { form: Form::Svg, data: out.into_bytes(), size }, std::mem::take(&mut self.losses)))
    }
}

impl Placed {
    fn simplify(&mut self) {
        let is_two = |dot| dot == BLACK || dot == WHITE || dot == CLEAR;
        let nothing = match self.blend {
            Blend::Over => return,
            Blend::Invert => BLACK,
            Blend::Darken if self.image.all(is_two) => {
                self.blend = Blend::Over;
                WHITE
            }
            Blend::Darken => return,
        };
        self.image.map(|dot| if dot == nothing { CLEAR } else { dot });
    }

    fn is_mask(&self) -> bool {
        // Alone it became one that covers.
        self.blend == Blend::Darken || self.image.all(|dot| dot == BLACK || dot == WHITE)
    }
}

fn bounds_of(image: &Image, matrix: &Matrix) -> Rect {
    let whole = Rect::of([0.0; 2], [image.width as f64, image.height as f64]);
    Rect::around(whole.corners().map(|corner| matrix.at(corner))).unwrap_or(whole)
}

/// Whether a bitmap is the next band of the last one: many programs cut large ones into bands.
fn continues(last: &Placed, image: &Image, matrix: &Matrix) -> bool {
    let ([a, b, c, d, e, f], [a2, b2, c2, d2, e2, f2]) = (last.matrix.0, matrix.0);
    let is_near = |a: f64, b: f64, dot: f64| (a - b).abs() < dot.abs() * 1e-3;
    let is_jpeg = |image: &Image| matches!(image.dots, Dots::Jpeg(_));
    last.image.width == image.width
        && !is_jpeg(&last.image)
        && !is_jpeg(image)
        && [b, c, b2, c2] == [0.0; 4]
        && is_near(a * image.width as f64, a2 * image.width as f64, a)
        && is_near(d * image.height as f64, d2 * image.height as f64, d)
        && is_near(e, e2, a)
        && is_near(f + d * last.image.height as f64, f2, d)
}

/// Adds the rows of one bitmap to another that is as wide.
fn join(image: &mut Image, more: Image) {
    let height = image.height + more.height;
    let count = more.width * more.height;
    let all = |image: &Image| match &image.dots {
        Dots::Full(dots) => dots.clone(),
        _ => {
            (0..image.width * image.height).map(|at| image.dot(at % image.width, at / image.width)).collect()
        }
    };
    if let (Dots::Few(numbers, colors), Dots::Few(others, other_colors)) = (&mut image.dots, &more.dots) {
        let mut known = colors.clone();
        let places: Vec<usize> = other_colors
            .iter()
            .map(|color| {
                known.iter().position(|known| known == color).unwrap_or_else(|| {
                    known.push(*color);
                    known.len() - 1
                })
            })
            .collect();
        if known.len() <= 256 {
            let last = known.len().saturating_sub(1);
            numbers.extend(others.iter().map(|&n| places.get(usize::from(n)).map_or(last, |&to| to) as u8));
            *colors = known;
            image.height = height;
            return;
        }
    }
    let mut dots = all(image);
    dots.reserve(count);
    dots.extend(all(&more));
    *image = Image { width: image.width, height, dots: Dots::Full(dots) };
}

/// What becomes of a dot when another comes over it. Where nothing is yet is paper.
fn blended(below: Dot, dot: Dot, blend: Blend) -> Dot {
    if dot[3] == 0 {
        return below;
    }
    let paper = if below[3] == 0 { WHITE } else { below };
    let each = |of: fn(u8, u8) -> u8| [of(paper[0], dot[0]), of(paper[1], dot[1]), of(paper[2], dot[2]), 255];
    match blend {
        Blend::Over if dot[3] == 255 || below == CLEAR => dot,
        Blend::Over => {
            let part = |below: u8, above: u8| {
                let above_part = u32::from(dot[3]);
                ((u32::from(above) * above_part + u32::from(below) * (255 - above_part)) / 255) as u8
            };
            [part(paper[0], dot[0]), part(paper[1], dot[1]), part(paper[2], dot[2]), 255]
        }
        Blend::Invert => each(|below, above| below.abs_diff(above)),
        Blend::Darken => each(|below, above| (u32::from(below) * u32::from(above) / 255) as u8),
    }
}

fn attribute(out: &mut String, name: &str, n: f64) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    number(out, n);
    out.push('"');
}

/// Writes a colour or what stands for it as the attribute `name`: `fill`, `stroke` or `stop`.
fn paint(out: &mut String, name: &str, paint: Paint) {
    let color = if name == "stop" { "stop-color" } else { name };
    match paint {
        // It is what there is without a word about it.
        Paint::Color(BLACK) if name == "fill" => {}
        Paint::Color([r, g, b, a]) => {
            out.push_str(&format!(" {color}=\"#{r:02x}{g:02x}{b:02x}\""));
            if a != 255 {
                attribute(out, &format!("{name}-opacity"), f64::from(a) / 255.0);
            }
        }
        Paint::None => out.push_str(&format!(" {color}=\"none\"")),
        Paint::Made(number) => out.push_str(&format!(" {color}=\"url(#m{number})\"")),
    }
}

fn write_stroke(out: &mut String, stroke: &Stroke) {
    paint(out, "stroke", stroke.paint);
    attribute(out, "stroke-width", stroke.width);
    if !stroke.dashes.is_empty() {
        out.push_str(" stroke-dasharray=\"");
        for (at, dash) in stroke.dashes.iter().enumerate() {
            out.push_str(if at == 0 { "" } else { " " });
            number(out, *dash);
        }
        out.push('"');
    }
    if stroke.cap != "butt" {
        out.push_str(&format!(" stroke-linecap=\"{}\"", stroke.cap));
    }
    if stroke.join != "miter" {
        out.push_str(&format!(" stroke-linejoin=\"{}\"", stroke.join));
    }
}

fn write_looks(out: &mut String, looks: &Looks) {
    // A name with a quote or a comma in it would be another one.
    let name: String = looks.font.chars().filter(|c| !matches!(c, '\'' | '"' | ',')).collect();
    out.push_str(" font-family=\"'");
    escape(out, &name);
    out.push_str("', ");
    out.push_str(like(&name));
    out.push_str("\" font-size=\"");
    number(out, looks.size);
    out.push('"');
    if looks.is_bold {
        out.push_str(" font-weight=\"bold\"");
    }
    if looks.is_italic {
        out.push_str(" font-style=\"italic\"");
    }
    match (looks.is_underlined, looks.is_struck) {
        (true, true) => out.push_str(" text-decoration=\"underline line-through\""),
        (true, false) => out.push_str(" text-decoration=\"underline\""),
        (false, true) => out.push_str(" text-decoration=\"line-through\""),
        (false, false) => {}
    }
    for (name, space) in [("letter-spacing", looks.letter_space), ("word-spacing", looks.word_space)] {
        if space != 0.0 {
            attribute(out, name, space);
        }
    }
    paint(out, "fill", looks.fill);
    if let Some(stroke) = &looks.outline {
        write_stroke(out, stroke);
    }
}

fn write_matrix(out: &mut String, matrix: &Matrix) {
    if *matrix == Matrix::SAME {
        return;
    }
    out.push_str(" transform=\"matrix(");
    for (at, n) in matrix.0.into_iter().enumerate() {
        out.push_str(if at == 0 { "" } else { " " });
        precise(out, n, 6);
    }
    out.push_str(")\"");
}

/// Writes text as XML has it, without what XML cannot have.
fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
}

fn base64(out: &mut String, data: &[u8]) {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    out.reserve(data.len().div_ceil(3) * 4);
    for three in data.chunks(3) {
        let bits =
            three.iter().fold(0, |bits: u32, &byte| bits << 8 | u32::from(byte)) << (8 * (3 - three.len()));
        for at in 0..4 {
            out.push(if at <= three.len() {
                LETTERS[(bits >> (18 - 6 * at) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
}

/// What kind of letters a font has, for whoever lacks it.
fn like(font: &str) -> &'static str {
    const SAME: [&str; 6] = ["courier", "monaco", "typewriter", "terminal", "mono", "fixed"];
    const SERIFS: [&str; 14] = [
        "times", "tms", "roman", "new york", "palatino", "bookman", "century", "garamond", "serif", "dutch",
        "symbol", "toronto", "athens", "goudy",
    ];
    let font = font.to_lowercase();
    let has = |names: &[&str]| names.iter().any(|name| font.contains(name));
    if has(&SAME) {
        "monospace"
    } else if has(&SERIFS) && !font.contains("sans") {
        "serif"
    } else {
        "sans-serif"
    }
}
