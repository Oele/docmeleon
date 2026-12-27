//! Lengths, all in one unit that the units of the formats fit in.

use std::ops::{Add, Neg, Sub};

/// A unit that a file counts in, by how many of it go in an inch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Unit(u32);

impl Unit {
    /// A point: 72 to the inch.
    pub const POINT: Unit = Unit(72);
    /// Half a point.
    pub const HALF_POINT: Unit = Unit(144);
    /// A quarter of a point.
    pub const QUARTER_POINT: Unit = Unit(288);
    /// A twentieth of a point.
    pub const TWIP: Unit = Unit(1440);

    /// The unit of which so many go in an inch; 0 is taken as 1.
    pub const fn per_inch(n: u32) -> Unit {
        Unit(if n == 0 { 1 } else { n })
    }
}

/// A length: a whole number of 1/914,400 inch.
///
/// Twips, half and quarter points, 1/1200 inch, thousandths of a millimetre and the usual dots of printers and
/// screens fit in it exactly. Lengths never overflow: what is too long is as long as can be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Length(i64);

impl Length {
    /// No length at all.
    pub const ZERO: Length = Length(0);
    /// How many of the smallest length go in an inch.
    pub const PER_INCH: i64 = 914_400;

    /// So many of the smallest length.
    pub const fn from_smallest(n: i64) -> Length {
        Length(n)
    }

    /// How many of the smallest length it is.
    pub const fn smallest(self) -> i64 {
        self.0
    }

    /// `n` of a unit. Exact if the unit goes into the smallest length, rounded as [`divide`] does otherwise.
    pub const fn new(n: i64, unit: Unit) -> Length {
        Length(divide(n as i128 * Self::PER_INCH as i128, unit.0 as i128))
    }

    /// `n` points.
    pub const fn points(n: i64) -> Length {
        Length::new(n, Unit::POINT)
    }

    /// `n` twips.
    pub const fn twips(n: i64) -> Length {
        Length::new(n, Unit::TWIP)
    }

    /// How many of a unit it is, rounded as [`divide`] does.
    pub const fn in_units(self, unit: Unit) -> i64 {
        divide(self.0 as i128 * unit.0 as i128, Self::PER_INCH as i128)
    }

    /// It times `part` / `whole`, rounded as [`divide`] does. Nothing if `whole` is 0.
    pub const fn scaled(self, part: i64, whole: i64) -> Length {
        if whole == 0 { Length::ZERO } else { Length(divide(self.0 as i128 * part as i128, whole as i128)) }
    }
}

/// `n / d` rounded to the nearest whole number, halves away from zero, and at most what an `i64` can be. It is the
/// only way in which lengths are rounded. `d` is not 0.
pub const fn divide(n: i128, d: i128) -> i64 {
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    let half = d / 2;
    // With an odd divisor there are no halves, and `half` is just below one.
    let rounded = if n < 0 { (n - half) / d } else { (n + half) / d };
    if rounded > i64::MAX as i128 {
        i64::MAX
    } else if rounded < i64::MIN as i128 {
        i64::MIN
    } else {
        rounded as i64
    }
}

impl Add for Length {
    type Output = Length;
    fn add(self, other: Length) -> Length {
        Length(self.0.saturating_add(other.0))
    }
}

impl Sub for Length {
    type Output = Length;
    fn sub(self, other: Length) -> Length {
        Length(self.0.saturating_sub(other.0))
    }
}

impl Neg for Length {
    type Output = Length;
    fn neg(self) -> Length {
        Length(self.0.saturating_neg())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_of_the_formats_are_exact() {
        for per_inch in [72, 80, 96, 144, 160, 288, 300, 360, 600, 1200, 1440, 3600, 7200, 25_400] {
            assert_eq!(Length::PER_INCH % i64::from(per_inch), 0, "{per_inch}");
        }
    }

    #[test]
    fn every_number_of_a_unit_comes_back() {
        // Also of units that do not fit, such as 1/1000 or 1/65536 inch.
        for per_inch in [72, 144, 1000, 1200, 1440, 7777, 65_536] {
            let unit = Unit::per_inch(per_inch);
            for n in (-70_000..70_000).chain([i64::from(i32::MIN), i64::from(i32::MAX)]) {
                assert_eq!(Length::new(n, unit).in_units(unit), n, "{n} of {per_inch}");
            }
        }
    }

    #[test]
    fn halves_go_away_from_zero() {
        assert_eq!([5, -5, 4, -4, 7, -7].map(|n| divide(n, 10)), [1, -1, 0, 0, 1, -1]);
        assert_eq!([1, 2, -1, -2].map(|n| divide(n, 3)), [0, 1, 0, -1]);
        assert_eq!([3, -3].map(|n| divide(n, -2)), [-2, 2]);
    }

    #[test]
    fn nothing_overflows() {
        let most = Length::new(i64::MAX, Unit::POINT);
        assert_eq!((most + most, -most - most), (most, Length(i64::MIN)));
        assert_eq!(most.in_units(Unit::per_inch(u32::MAX)), i64::MAX);
        assert_eq!(most.scaled(i64::MIN, 1), Length(i64::MIN));
        assert_eq!(most.scaled(1, 0), Length::ZERO);
    }
}
