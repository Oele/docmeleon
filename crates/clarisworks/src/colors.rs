//! The colours that a number stands for: sixteen of the program's own, and then the others of the Macintosh's 256.

/// The first sixteen.
const FIRST: [[u8; 3]; 16] = [
    [0xff, 0xff, 0xff],
    [0x00, 0x00, 0x00],
    [0x77, 0x77, 0x77],
    [0x55, 0x55, 0x55],
    [0xff, 0xff, 0x00],
    [0xff, 0x66, 0x00],
    [0xdd, 0x00, 0x00],
    [0xff, 0x00, 0x99],
    [0x66, 0x00, 0x99],
    [0x00, 0x00, 0xdd],
    [0x00, 0x99, 0xff],
    [0x00, 0xee, 0x00],
    [0x00, 0x66, 0x00],
    [0x66, 0x33, 0x00],
    [0x99, 0x66, 0x33],
    [0xbb, 0xbb, 0xbb],
];

/// The number of black.
pub(crate) const BLACK: u8 = 1;

/// The 256 colours of the Macintosh: each part in six steps from the lightest, and then red, green, blue and grey in the ten steps
/// between those.
fn system(number: usize) -> [u8; 3] {
    match number {
        0..215 => [number / 36, number / 6 % 6, number % 6].map(|step| 0xff - 0x33 * step as u8),
        215..255 => {
            let (part, step) = ((number - 215) / 10, (number - 215) % 10);
            // Sixteen steps without those that are in the others.
            let light = 0x11 * [14, 13, 11, 10, 8, 7, 5, 4, 2, 1][step];
            [0, 1, 2].map(|of| if part == 3 || part == of { light } else { 0 })
        }
        _ => [0; 3],
    }
}

/// The colours by their numbers.
pub(crate) fn colors() -> [[u8; 3]; 256] {
    let mut colors = [[0; 3]; 256];
    colors[..16].copy_from_slice(&FIRST);
    // The program's red is not the first of the ten, but takes its place.
    let is_first = |color: [u8; 3]| color == [0xee, 0, 0] || color != FIRST[6] && FIRST.contains(&color);
    let others = (0..256).map(system).filter(|&color| !is_first(color));
    for (color, other) in colors[16..].iter_mut().zip(others) {
        *color = other;
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixteen_and_the_others() {
        let colors = colors();
        let known = [
            (1, [0; 3]),
            (16, [0xff, 0xff, 0xcc]),
            (47, [0xff, 0, 0]),
            (195, [0, 0xcc, 0xff]),
            (217, [0, 0, 0xff]),
            (222, [0xdd, 0, 0]),
            (242, [0, 0, 0xaa]),
            (250, [0xdd; 3]),
            (255, [0x11; 3]),
        ];
        for (number, color) in known {
            assert_eq!(colors[number], color, "{number}");
        }
    }
}
