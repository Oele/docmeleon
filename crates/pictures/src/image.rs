//! Bitmaps, whatever they were in the file.

use docmeleon_core::{Budget, Error};

/// Red, green, blue and how much of it covers what is below.
pub(crate) type Dot = [u8; 4];

pub(crate) const CLEAR: Dot = [0; 4];
pub(crate) const WHITE: Dot = [255; 4];
pub(crate) const BLACK: Dot = [0, 0, 0, 255];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) dots: Dots,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Dots {
    /// A number for each dot, and what the numbers are: never more than 256, and no number without one.
    Few(Vec<u8>, Vec<Dot>),
    Full(Vec<Dot>),
    /// A JPEG file.
    Jpeg(Vec<u8>),
}

impl Image {
    /// One with a number for each dot, all 0. `colors` must hold one for each number that will be put into it.
    pub(crate) fn few(
        width: usize,
        height: usize,
        colors: Vec<Dot>,
        budget: &mut Budget,
    ) -> Result<Image, Error> {
        let len = pay(width, height, 1, budget)?;
        Ok(Image { width, height, dots: Dots::Few(vec![0; len], colors) })
    }

    /// One that shows nothing yet.
    pub(crate) fn full(width: usize, height: usize, budget: &mut Budget) -> Result<Image, Error> {
        let len = pay(width, height, 4, budget)?;
        Ok(Image { width, height, dots: Dots::Full(vec![CLEAR; len]) })
    }

    pub(crate) fn dot(&self, x: usize, y: usize) -> Dot {
        let at = y * self.width + x;
        match &self.dots {
            Dots::Few(numbers, colors) => colors.get(usize::from(numbers[at])).copied().unwrap_or(BLACK),
            Dots::Full(dots) => dots[at],
            Dots::Jpeg(_) => BLACK,
        }
    }

    /// Changes every colour.
    pub(crate) fn map(&mut self, change: impl Fn(Dot) -> Dot) {
        match &mut self.dots {
            Dots::Few(_, dots) | Dots::Full(dots) => dots.iter_mut().for_each(|dot| *dot = change(*dot)),
            Dots::Jpeg(_) => {}
        }
    }

    /// Whether all colours are so.
    pub(crate) fn all(&self, is: impl Fn(Dot) -> bool) -> bool {
        match &self.dots {
            Dots::Few(_, dots) | Dots::Full(dots) => dots.iter().all(|&dot| is(dot)),
            Dots::Jpeg(_) => is(BLACK),
        }
    }

    /// The part from `x`, `y` on. It must be inside.
    pub(crate) fn part(
        &self,
        [x, y]: [usize; 2],
        [width, height]: [usize; 2],
        budget: &mut Budget,
    ) -> Result<Image, Error> {
        fn cut<T: Copy>(
            all: &[T],
            row: usize,
            x: usize,
            width: usize,
            rows: std::ops::Range<usize>,
        ) -> Vec<T> {
            rows.flat_map(|y| &all[y * row + x..][..width]).copied().collect()
        }
        let rows = y..y + height;
        let dots = match &self.dots {
            Dots::Few(numbers, colors) => {
                pay(width, height, 1, budget)?;
                Dots::Few(cut(numbers, self.width, x, width, rows), colors.clone())
            }
            Dots::Full(dots) => {
                pay(width, height, 4, budget)?;
                Dots::Full(cut(dots, self.width, x, width, rows))
            }
            Dots::Jpeg(data) => return Ok(Image { dots: Dots::Jpeg(data.clone()), ..*self }),
        };
        Ok(Image { width, height, dots })
    }

    /// Turns it over: left and right, or top and bottom.
    pub(crate) fn turn(&mut self, across: bool, down: bool) {
        fn turn<T>(all: &mut [T], width: usize, across: bool, down: bool) {
            if across != down {
                all.chunks_mut(width).for_each(<[T]>::reverse);
            }
            if down {
                all.reverse();
            }
        }
        match &mut self.dots {
            Dots::Few(numbers, _) => turn(numbers, self.width, across, down),
            Dots::Full(dots) => turn(dots, self.width, across, down),
            Dots::Jpeg(_) => {}
        }
    }

    /// The same with numbers for its colours, if there are no more than 256.
    pub(crate) fn fewer(self) -> Image {
        let Dots::Full(dots) = &self.dots else { return self };
        let mut colors: Vec<Dot> = Vec::new();
        let mut known = std::collections::HashMap::new();
        let mut numbers = Vec::with_capacity(dots.len());
        for dot in dots {
            let number = *known.entry(*dot).or_insert_with(|| {
                colors.push(*dot);
                colors.len() - 1
            });
            let Ok(number) = u8::try_from(number) else { return self };
            numbers.push(number);
        }
        Image { dots: Dots::Few(numbers, colors), ..self }
    }
}

impl Image {
    /// The same without the colours that no dot has.
    pub(crate) fn tidy(&mut self) {
        let Dots::Few(numbers, colors) = &mut self.dots else { return };
        let mut is_used = [false; 256];
        for &number in &*numbers {
            is_used[usize::from(number)] = true;
        }
        let mut places = [0; 256];
        let mut kept = Vec::new();
        for (number, _) in is_used.iter().enumerate().filter(|used| *used.1) {
            let color = colors.get(number).copied().unwrap_or(BLACK);
            places[number] = kept.iter().position(|&known| known == color).unwrap_or_else(|| {
                kept.push(color);
                kept.len() - 1
            }) as u8;
        }
        numbers.iter_mut().for_each(|number| *number = places[usize::from(*number)]);
        *colors = kept;
    }
}

/// Pays for a bitmap and says how many dots it has.
fn pay(width: usize, height: usize, each: usize, budget: &mut Budget) -> Result<usize, Error> {
    let len = width.saturating_mul(height);
    budget.memory(len.saturating_mul(each))?;
    budget.work(len)?;
    Ok(len)
}
