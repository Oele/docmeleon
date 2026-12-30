//! Pictures of old documents as programs of today show them: QuickDraw's PICT, Windows metafiles (WMF), bitmaps of Windows,
//! WordPerfect's graphics (WPG), GEM's metafiles and bitmaps, and pictures of the Amiga (ILBM) become SVG, or PNG where the picture is
//! nothing but one bitmap.
//!
//! What a picture says is said again, and nothing more: lines stay lines, text stays text with the name of its font, and only
//! bitmaps are bitmaps. What cannot be said is counted in the [`Losses`].

mod bytes;
mod dib;
mod draw;
mod gem;
mod ilbm;
mod image;
mod letters;
mod pict;
mod png;
mod shape;
mod wmf;
mod wpg;

use docmeleon_core::{Budget, Error, Length, Limits, Losses};

/// What a picture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A bitmap of Windows, with or without the header of a file. It becomes a PNG.
    Dib,
    /// QuickDraw's, version 1 or 2, with or without the 512 bytes that a file has before it.
    Pict,
    /// A Windows metafile, with or without the header of a file.
    Wmf,
    /// WordPerfect's graphics, version 1 or 2.
    Wpg,
    /// A metafile of GEM.
    Gem,
    /// A bitmap of GEM, with colours or without. It becomes a PNG.
    GemImage,
    /// A picture of the Amiga: a form `ILBM` of IFF. It becomes a PNG.
    Ilbm,
}

/// What it became.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    /// A PNG file: the picture was a bitmap.
    Png,
    /// A JPEG file: the picture was nothing but this photograph, which is as it was.
    Jpeg,
    /// An SVG file.
    Svg,
}

/// A picture for programs of today.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Converted {
    /// What it is.
    pub form: Form,
    /// The file.
    pub data: Vec<u8>,
    /// How wide and high it is, if it says so itself: most metafiles leave that to the document.
    pub size: Option<(Length, Length)>,
}

/// Makes a PNG, JPEG or SVG file of a picture.
pub fn convert(kind: Kind, data: &[u8], limits: &Limits) -> Result<(Converted, Losses), Error> {
    convert_within(kind, data, &mut Budget::new(limits))
}

/// The same for one of many pictures, which share a budget. Of that the steps are paid, and the memory of what comes out. What it takes
/// on the way is free again.
pub fn convert_within(kind: Kind, data: &[u8], budget: &mut Budget) -> Result<(Converted, Losses), Error> {
    let mut drawing = draw::Drawing::new(budget.clone());
    let read = match kind {
        Kind::Dib => dib::draw(data, &mut drawing),
        Kind::Pict => pict::read(data, &mut drawing),
        Kind::Wmf => wmf::read(data, &mut drawing),
        Kind::Wpg => wpg::read(data, &mut drawing),
        Kind::Gem => gem::read(data, &mut drawing),
        Kind::GemImage => gem::draw_image(data, &mut drawing),
        Kind::Ilbm => ilbm::draw(data, &mut drawing),
    };
    let made = read.and_then(|()| drawing.finish());
    budget.settle(&drawing.budget);
    let made = made?;
    budget.memory(made.0.data.len())?;
    Ok(made)
}
