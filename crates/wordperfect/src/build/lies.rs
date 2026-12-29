//! How a picture lies in its box. WordPerfect makes it as large as fits there without another form, and then larger, smaller or moved as was
//! asked for.

use docmeleon_core::Length;
use docmeleon_text::{PictureId, PlacedPicture, Sides};

use super::state::length;

/// One, in numbers with a fixed point.
pub(crate) const ONE: i32 = 1 << 16;

/// How a picture lies in its box. All that is for two directions is for across first, and then for down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lies {
    /// Between which of these it lies if there is room beside it: 0 for the left or the top, 1 for the right or the bottom, 2 for the middle.
    pub(crate) sides: [u8; 2],
    /// It takes the form of the box, instead of its own.
    pub(crate) is_stretched: bool,
    /// How wide and high it is by itself; 0 if that is not known.
    pub(crate) own: [i32; 2],
    /// How much larger it is than it would be to fit in the box, in 65536ths.
    pub(crate) scale: [i32; 2],
    /// How far it is moved to the right and up, in 65536ths of the size with which it fits, and how far beyond that.
    pub(crate) moved: [i32; 2],
    pub(crate) shift: [i32; 2],
    /// It is turned, turned over, or has other colours.
    pub(crate) is_other: bool,
}

impl Default for Lies {
    fn default() -> Lies {
        Lies {
            sides: [2; 2],
            is_stretched: false,
            own: [0; 2],
            scale: [ONE; 2],
            moved: [0; 2],
            shift: [0; 2],
            is_other: false,
        }
    }
}

impl Lies {
    /// The picture in a box of this size, of which 0 is as large as what is in it. `inside` is the room at the edges of the box that is not for
    /// the picture.
    pub(crate) fn place(&self, picture: PictureId, size: [i32; 2], inside: Sides<i32>) -> PlacedPicture {
        let mut placed = PlacedPicture::new(picture);
        let edges =
            [[inside.left, inside.right], [inside.top, inside.bottom]].map(|sides| sides.map(i64::from));
        let own = self.own.map(i64::from);
        let has_own = own[0] > 0 && own[1] > 0;
        let mut room = [0, 1].map(|i| match size[i] {
            ..=0 => 0,
            size => (i64::from(size) - edges[i][0] - edges[i][1]).max(1),
        });
        if has_own {
            room = match room {
                [0, 0] => own,
                [0, high] => [own[0] * high / own[1], high],
                [wide, 0] => [wide, own[1] * wide / own[0]],
                both => both,
            }
            .map(|side| side.max(1));
        }
        let shown = [0, 1].map(|i| if room[i] > 0 { room[i] + edges[i][0] + edges[i][1] } else { 0 });
        [placed.width, placed.height] = shown.map(|side| (side > 0).then(|| wide(side)));
        if room.contains(&0) {
            return placed;
        }

        let mut fit = room;
        if has_own && !self.is_stretched {
            // Whichever side is the first to be as large as there is room for.
            fit = if own[0] * room[1] < own[1] * room[0] {
                [own[0] * room[1] / own[1], room[1]]
            } else {
                [room[0], own[1] * room[0] / own[0]]
            };
        }
        let is_plain = (self.scale, self.moved, self.shift) == ([ONE; 2], [0; 2], [0; 2]);
        let cut = [0, 1].map(|i| {
            let beside = room[i] - fit[i];
            // Of a size that is rounded a hundredth of an inch may be left.
            if is_plain && edges[i] == [0; 2] && beside <= 12 {
                return [0; 2];
            }
            // In 65536ths, and twice that, until the end.
            let one = i64::from(ONE);
            let start = match self.sides[i] {
                0 => 0,
                1 => 2 * beside * one,
                _ => beside * one,
            };
            let moved = (fit[i] * i64::from(self.moved[i])).saturating_add(i64::from(self.shift[i]) * one);
            let big = fit[i] * i64::from(self.scale[i]).max(0);
            // It grows from its middle, and what is up is less from the top.
            let start = start + fit[i] * one - big + if i == 0 { 2 * moved } else { -2 * moved };
            let whole = |n: i64| (n + one).div_euclid(2 * one);
            let start = whole(start);
            let big = whole(2 * big);
            [-start - edges[i][0], start + big - room[i] - edges[i][1]]
        });
        let [[left, right], [top, bottom]] = cut.map(|sides| sides.map(wide));
        placed.crop = Sides { top, right, bottom, left };
        placed
    }

    /// The same the other way round: how a picture lies in a box of this size, with so much of it cut off at each side.
    pub(crate) fn of_crop(size: [i32; 2], crop: Sides<i32>) -> Lies {
        let one = i64::from(ONE);
        let part = |n: i64, of: i64| {
            let (n, of) = (n * one, of.max(1));
            ((2 * n + of).div_euclid(2 * of)).clamp(i32::MIN.into(), i32::MAX.into()) as i32
        };
        let mut lies = Lies { is_stretched: true, own: size, ..Lies::default() };
        for (i, [before, after]) in [[crop.left, crop.right], [crop.top, crop.bottom]].into_iter().enumerate()
        {
            let (side, before, after) = (i64::from(size[i]), i64::from(before), i64::from(after));
            lies.scale[i] = part(side + before + after, side);
            // By how much its middle is moved.
            let moved = part(after - before, 2 * side);
            lies.moved[i] = if i == 0 { moved } else { -moved };
        }
        lies
    }

    /// The same where a picture always keeps its form, unless it is made larger one way than the other, and that is said in hundredths:
    /// these come first. `own` is how large it is by itself, or 0. It comes back within half a hundredth of its size.
    pub(crate) fn in_hundredths(own: [i32; 2], size: [i32; 2], crop: Sides<i32>) -> ([u16; 2], Lies) {
        let own = if own.iter().all(|&side| side > 0) { own } else { [0; 2] };
        let [box_wide, box_high] = size.map(|side| i64::from(side).max(1));
        let [wide, high] = own.map(i64::from);
        let fit = match own {
            [0, 0] => [box_wide, box_high],
            _ if wide * box_high < high * box_wide => [wide * box_high / high, box_high],
            _ => [box_wide, high * box_wide / wide],
        }
        .map(|side| side.max(1));
        let mut lies = Lies { own, ..Lies::default() };
        let cut = [[crop.left, crop.right], [crop.top, crop.bottom]].map(|sides| sides.map(i64::from));
        let mut hundredths = [100; 2];
        for (i, room) in [box_wide, box_high].into_iter().enumerate() {
            let [before, after] = cut[i];
            let asked = (room + before + after).max(0);
            // A size that was rounded is no reason to make it larger.
            if (asked - fit[i]).abs() > 12 {
                hundredths[i] = ((200 * asked + fit[i]) / (2 * fit[i])).clamp(1, u16::MAX.into()) as u16;
            }
            lies.scale[i] = i32::from(hundredths[i]) * ONE / 100;
            // It grows from its middle, which is where it would be.
            let moved = (after - before).div_euclid(2).clamp(i16::MIN.into(), i16::MAX.into()) as i32;
            lies.shift[i] = if i == 0 { moved } else { -moved };
        }
        (hundredths, lies)
    }
}

fn wide(n: i64) -> Length {
    length(n.clamp(i32::MIN.into(), i32::MAX.into()) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size of the box, and what is cut off at the left, at the right, at the top and at the bottom.
    fn placed(lies: Lies, size: [i32; 2], inside: Sides<i32>) -> ([Option<Length>; 2], [Length; 4]) {
        let PlacedPicture { width, height, crop, .. } = lies.place(PictureId(0), size, inside);
        ([width, height], [crop.left, crop.right, crop.top, crop.bottom])
    }

    #[test]
    fn a_picture_keeps_its_form() {
        let lies = Lies { own: [400, 200], ..Lies::default() };
        let of = |lies: Lies, size: [i32; 2]| placed(lies, size, Sides::default());
        let sized = |size: [i32; 2], cut: [i32; 4]| (size.map(|side| Some(length(side))), cut.map(length));
        assert_eq!(of(lies, [800, 400]), sized([800, 400], [0; 4]));
        assert_eq!(of(lies, [800, 800]), sized([800, 800], [0, 0, -200, -200]));
        assert_eq!(of(lies, [1200, 400]), sized([1200, 400], [-200, -200, 0, 0]));
        assert_eq!(of(Lies { sides: [0, 1], ..lies }, [1200, 400]), sized([1200, 400], [0, -400, 0, 0]));
        assert_eq!(of(Lies { sides: [0, 1], ..lies }, [800, 800]), sized([800, 800], [0, 0, -400, 0]));
        assert_eq!(of(Lies { is_stretched: true, ..lies }, [800, 800]), sized([800, 800], [0; 4]));
        // As large as it is by itself, or as its other side makes it.
        assert_eq!(of(lies, [0, 0]), sized([400, 200], [0; 4]));
        assert_eq!(of(lies, [800, 0]), sized([800, 400], [0; 4]));
        assert_eq!(of(lies, [0, 50]), sized([100, 50], [0; 4]));
        // Nothing says how large it is.
        assert_eq!(of(Lies::default(), [800, 0]), ([Some(length(800)), None], [length(0); 4]));
        assert_eq!(of(Lies::default(), [800, 600]), sized([800, 600], [0; 4]));
        // Some room at the edges.
        let inside = Sides { left: 100, right: 0, top: 10, bottom: 20 };
        assert_eq!(placed(lies, [900, 430], inside), sized([900, 430], [-100, 0, -10, -20]));
        assert_eq!(placed(lies, [900, 0], inside), sized([900, 430], [-100, 0, -10, -20]));
    }

    #[test]
    fn a_picture_that_is_larger_and_moved() {
        let lies = Lies { own: [400, 200], scale: [2 * ONE, ONE / 2], ..Lies::default() };
        let cut = |lies: Lies| placed(lies, [800, 400], Sides::default()).1;
        assert_eq!(cut(lies), [400, 400, -100, -100].map(length));
        // By a quarter of its size to the right, and by an eighth up.
        assert_eq!(cut(Lies { moved: [ONE / 4, ONE / 8], ..lies }), [200, 600, -50, -150].map(length));
        assert_eq!(cut(Lies { shift: [-30, 7], ..lies }), [430, 370, -93, -107].map(length));
    }

    #[test]
    fn what_is_cut_off_comes_back_in_hundredths() {
        let of = |own: [i32; 2], cut: [i32; 4]| {
            let [left, right, top, bottom] = cut;
            let (hundredths, lies) = Lies::in_hundredths(own, [800, 400], Sides { top, right, bottom, left });
            assert_eq!(placed(lies, [800, 400], Sides::default()).1, cut.map(length), "{own:?} {cut:?}");
            hundredths
        };
        // Of its own form, and of another one.
        for own in [[0; 2], [400, 200], [1200, 600]] {
            assert_eq!(of(own, [0; 4]), [100, 100]);
            assert_eq!(of(own, [100, 300, -40, 0]), [150, 90]);
        }
        assert_eq!(of([200, 200], [0; 4]), [200, 100]);
        // A size that was rounded.
        assert_eq!(of([1201, 600], [0; 4]), [100, 100]);
        assert_eq!(of([200, 200], [-200, -200, 0, 0]), [100, 100]);
        assert_eq!(of([800, 100], [0, 0, 10, 10]), [100, 420]);
        // Hardly anything is left of it, and it is moved as far as can be said.
        let lies = |crop| Lies::in_hundredths([0; 2], [800, 400], crop);
        let (hundredths, far) = lies(Sides { left: 90_000, right: -90_800, ..Sides::default() });
        assert_eq!((hundredths, far.shift), ([1, 100], [-32768, 0]));
    }

    #[test]
    fn what_is_cut_off_comes_back() {
        for size in [[1, 1], [600, 333], [26_401, 7]] {
            for cut in [[10, 20, 30, 40], [-7, 0, 0, 251], [0, -1, 9, -9], [26_000, -26_000, 1, 1]] {
                let [left, right, top, bottom] = cut;
                let lies = Lies::of_crop(size, Sides { top, right, bottom, left });
                // Nothing may be left of it.
                if size[0] + left + right >= 0 && size[1] + top + bottom >= 0 {
                    assert_eq!(placed(lies, size, Sides::default()).1, cut.map(length), "{size:?} {cut:?}");
                }
            }
        }
    }
}
