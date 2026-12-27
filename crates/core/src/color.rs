//! Colours.

/// A colour as red, green and blue of 16 bits each, which holds the 8 bits of most formats and the 16 of the Mac's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// Red.
    pub red: u16,
    /// Green.
    pub green: u16,
    /// Blue.
    pub blue: u16,
}

impl Rgb {
    /// Black.
    pub const BLACK: Rgb = Rgb { red: 0, green: 0, blue: 0 };
    /// White.
    pub const WHITE: Rgb = Rgb { red: 0xffff, green: 0xffff, blue: 0xffff };

    /// The colour with these parts of 8 bits.
    pub const fn from_bytes([red, green, blue]: [u8; 3]) -> Rgb {
        Rgb { red: red as u16 * 257, green: green as u16 * 257, blue: blue as u16 * 257 }
    }

    /// The nearest colour with parts of 8 bits.
    pub fn to_bytes(self) -> [u8; 3] {
        [self.red, self.green, self.blue].map(|part| ((u32::from(part) + 128) / 257) as u8)
    }
}

/// What something is coloured with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Color {
    /// What the program that shows the document takes by itself.
    #[default]
    Auto,
    /// This colour.
    Rgb(Rgb),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_come_back() {
        for b in 0..=255 {
            assert_eq!(Rgb::from_bytes([b, 255 - b, 7]).to_bytes(), [b, 255 - b, 7]);
        }
        assert_eq!(Rgb::from_bytes([255; 3]), Rgb::WHITE);
    }
}
