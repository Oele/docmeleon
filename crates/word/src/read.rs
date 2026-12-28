//! From a file to a document: what both formats have to work out from what they say.

pub mod chars;
pub mod inlines;
pub mod lists;
pub mod paras;
pub mod pictures;
pub mod room;
pub mod signs;
pub mod styles;
pub mod tables;

use docmeleon_core::{Color, Rgb};

/// The colour that so many thousandths of one on another come to. Without a word the one is black, and the other white.
pub fn mixed(fore: Color, back: Color, part: u32) -> Color {
    let rgb = |color, usual| match color {
        Color::Auto => usual,
        Color::Rgb(rgb) => rgb,
    };
    let (fore, back) = (rgb(fore, Rgb::BLACK).to_bytes(), rgb(back, Rgb::WHITE).to_bytes());
    let mix = |at: usize| {
        let sum = u32::from(fore[at]) * part + u32::from(back[at]) * (1000 - part);
        ((sum + 500) / 1000) as u8
    };
    Color::Rgb(Rgb::from_bytes([mix(0), mix(1), mix(2)]))
}
