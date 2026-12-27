//! What holds at a place in a text that is being written, and the codes that change it.

use std::rc::Rc;

use docmeleon_core::Rgb;
use docmeleon_text::TabKind;

use super::shapes::Face;
use crate::codes::Code;

/// How far tab stops are apart if nothing is said: half an inch.
pub(super) const HALF_INCH: i32 = 600;
/// So many tab stops a code has.
pub(super) const MOST_STOPS: usize = 40;
const NO_STOP: u16 = 0xffff;

/// Tab stops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ruler {
    /// From the edge of the paper, in their order, and what kind each is: 0 left, 1 in the middle, 2 right, 3 decimal, and 4 more
    /// with dots.
    pub(super) stops: Vec<(i32, u8)>,
    /// The left margin that they go along with, if they do.
    pub(super) margin: Option<i32>,
}

impl Ruler {
    /// One at every half inch, from this margin on, that go along with it.
    pub(super) fn plain(margin: i32) -> Ruler {
        let first = margin % HALF_INCH;
        let stops = (0..29).map(|n| (first + n * HALF_INCH, 0)).collect();
        Ruler { stops, margin: Some(margin) }
    }

    /// One at each of these places between the edges of a page, from the left one on, that go along with it.
    pub(super) fn every(apart: i32, edges: [i32; 2]) -> Ruler {
        if apart == HALF_INCH {
            return Ruler::plain(edges[0]);
        }
        // As many as a paragraph with stops of its own has.
        let places = (0..MOST_STOPS as i32 - 1).map(|n| edges[0].saturating_add(n.saturating_mul(apart)));
        let places = places.take_while(|&place| place <= edges[1]);
        let count = if apart > 0 { MOST_STOPS } else { 1 };
        Ruler { stops: places.take(count).map(|place| (place, 0)).collect(), margin: Some(edges[0]) }
    }

    /// The stops between two places, with this left margin.
    pub(super) fn within(&self, left: i32, from: i32, to: i32) -> impl Iterator<Item = (i32, u8)> {
        let along = self.margin.map_or(0, |margin| left - margin);
        let stops = self.stops.iter().map(move |&(place, kind)| (place + along, kind));
        stops.filter(move |stop| (from..=to).contains(&stop.0))
    }

    fn put(&self, data: &mut Vec<u8>) {
        let count = self.stops.len().min(MOST_STOPS);
        for i in 0..MOST_STOPS {
            let place = self.stops.get(i).map_or(NO_STOP, |stop| word(stop.0));
            data.extend(place.to_le_bytes());
        }
        let kind = |i: usize| if i < count { self.stops[i].1 } else { 0 };
        data.extend((0..MOST_STOPS / 2).map(|i| kind(2 * i) << 4 | kind(2 * i + 1)));
    }
}

/// The number of a kind of tab stop.
pub(super) fn number_of(kind: TabKind) -> Option<u8> {
    match kind {
        TabKind::Left => Some(0),
        TabKind::Center => Some(1),
        TabKind::Right => Some(2),
        TabKind::Decimal => Some(3),
        TabKind::Bar => None,
    }
}

/// A place or a length as a file has it.
pub(super) fn word(n: i32) -> u16 {
    n.clamp(0, 0xfffe) as u16
}

/// All that codes in a text change for what comes after them, but for attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Held {
    pub(super) face: Rc<Face>,
    pub(super) color: Rgb,
    /// None if nothing says it: that of the program.
    pub(super) language: Option<[u8; 2]>,
    /// Bit 0: spaces are underlined too; bit 1: and tabs.
    pub(super) underlines: u8,
    /// From the left and from the right edge of the paper.
    pub(super) margins: [i32; 2],
    /// 0 left, 1 both, 2 in the middle, 3 right.
    pub(super) alignment: u8,
    /// In 256ths of a line.
    pub(super) spacing: u16,
    /// From line to line, or 0 for as high as the letters.
    pub(super) height: u16,
    /// What the end of a paragraph adds below its line.
    pub(super) leading: u16,
    pub(super) no_lone_lines: bool,
    pub(super) ruler: Rc<Ruler>,
}

impl Held {
    /// What holds in WordPerfect as it comes, but with this font.
    pub(super) fn of_program(face: Rc<Face>) -> Held {
        Held {
            face,
            color: Rgb::BLACK,
            language: None,
            underlines: 1,
            margins: [2 * HALF_INCH; 2],
            alignment: 1,
            spacing: 256,
            height: 0,
            leading: 0,
            no_lone_lines: false,
            ruler: Rc::new(Ruler::plain(2 * HALF_INCH)),
        }
    }

    /// How high a line of this is.
    pub(super) fn line(&self) -> i32 {
        match self.height {
            0 => self.face.height() * i32::from(self.spacing) / 256,
            height => height.into(),
        }
    }

    pub(super) fn put_face(&self, to: &Face, out: &mut Vec<u8>) {
        let mut data = vec![self.face.number];
        data.extend(to.describe());
        data.push(to.number);
        data.extend(to.check().to_le_bytes());
        data.extend(to.size.to_le_bytes());
        data.push(to.flags());
        put(&Code::Group(0xd1, 1, &data), out);
    }

    /// Puts the codes for all that `to` has otherwise than this about paragraphs, or otherwise than `also`. Each code has what
    /// held before it as well: the program goes back through a text too.
    pub(super) fn put_paragraph(&self, to: &Held, also: Option<&Held>, out: &mut Vec<u8>) {
        macro_rules! differs {
            ($field:ident) => {
                self.$field != to.$field || also.is_some_and(|also| also.$field != to.$field)
            };
        }
        let mut pair = |which: u8, old: &[u16], new: &[u16]| {
            let data: Vec<u8> = old.iter().chain(new).flat_map(|n| n.to_le_bytes()).collect();
            put(&Code::Group(0xd0, which, &data), out);
        };
        if differs!(margins) {
            pair(1, &self.margins.map(word), &to.margins.map(word));
        }
        if differs!(spacing) {
            pair(2, &[self.spacing], &[to.spacing]);
        }
        if differs!(height) {
            pair(0, &[self.height], &[to.height]);
        }
        if differs!(ruler) {
            let mut data = Vec::with_capacity(204);
            self.ruler.put(&mut data);
            to.ruler.put(&mut data);
            for ruler in [&self.ruler, &to.ruler] {
                data.extend(ruler.margin.map_or(NO_STOP, word).to_le_bytes());
            }
            put(&Code::Group(0xd0, 4, &data), out);
        }
        if differs!(alignment) {
            put(&Code::Group(0xd0, 6, &[self.alignment, to.alignment]), out);
        }
        if differs!(leading) {
            let words = [0, self.leading, 0, to.leading];
            let data: Vec<u8> = words.into_iter().flat_map(u16::to_le_bytes).collect();
            put(&Code::Group(0xd9, 5, &data), out);
        }
        if differs!(no_lone_lines) {
            out.push(if to.no_lone_lines { 0x8a } else { 0x8b });
        }
    }

    /// The same for characters.
    pub(super) fn put_characters(&self, to: &Held, also: Option<&Held>, out: &mut Vec<u8>) {
        macro_rules! differs {
            ($field:ident) => {
                self.$field != to.$field || also.is_some_and(|also| also.$field != to.$field)
            };
        }
        if differs!(face) {
            self.put_face(&to.face, out);
        }
        if differs!(color) {
            put(&Code::Group(0xd1, 0, &[self.color.to_bytes(), to.color.to_bytes()].concat()), out);
        }
        if let Some(language) = to.language.filter(|_| differs!(language)) {
            put(&Code::Group(0xd3, 17, &[self.language.unwrap_or(*b"US"), language].concat()), out);
        }
        if differs!(underlines) {
            put(&Code::Group(0xd3, 1, &[self.underlines, to.underlines]), out);
        }
    }

    /// Takes over what the other says about paragraphs.
    pub(super) fn take_paragraph(&mut self, from: &Held) {
        let Held { face, color, language, underlines, .. } = self.clone();
        *self = Held { face, color, language, underlines, ..from.clone() };
    }

    /// The same for characters.
    pub(super) fn take_characters(&mut self, from: &Held) {
        let Held { face, color, language, underlines, .. } = from.clone();
        *self = Held { face, color, language, underlines, ..self.clone() };
    }
}

/// Puts a code whose length is known to be right.
pub(super) fn put(code: &Code<'_>, out: &mut Vec<u8>) {
    let is_put = code.put(out);
    debug_assert!(is_put, "a code of a wrong length");
}
