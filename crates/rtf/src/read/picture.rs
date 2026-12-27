//! Pictures.

use std::sync::Arc;

use docmeleon_core::{Error, How, Length, Unit, What};
use docmeleon_text::{InlineKind, Picture, PictureId, PictureKind, PlacedPicture, Sides};

use super::Reader;

/// A picture while it is read.
#[derive(Default)]
pub(super) struct PictureBuild {
    pub(super) data: Vec<u8>,
    /// The first of two digits.
    digit: Option<u8>,
    kind: Option<PictureKind>,
    /// In the picture's own units, and in twips.
    size: [Option<i32>; 2],
    goal: [Option<i32>; 2],
    /// In percent.
    scale: [Option<i32>; 2],
    crop: Sides<i32>,
    /// The property that is read, by its name.
    prop: String,
    description: Option<String>,
}

/// The property that says what is to be seen in a picture.
pub(crate) const DESCRIPTION: &str = "wzDescription";

impl PictureBuild {
    pub(super) fn digits(&mut self, text: &[u8]) {
        for d in text.iter().filter_map(|&b| char::from(b).to_digit(16)) {
            match self.digit.take() {
                Some(first) => self.data.push(first << 4 | d as u8),
                None => self.digit = Some(d as u8),
            }
        }
    }

    /// The name of a property comes, or what it is.
    pub(super) fn start_prop(&mut self, is_name: bool) {
        if is_name {
            self.prop.clear();
        } else if self.prop == DESCRIPTION {
            self.description = Some(String::new());
        }
    }

    pub(super) fn prop(&mut self, is_name: bool, text: &str) {
        let text = text.chars().filter(|c| !c.is_control());
        if is_name {
            self.prop.extend(text);
        } else if let Some(description) = self.description.as_mut().filter(|_| self.prop == DESCRIPTION) {
            description.extend(text);
        }
    }

    pub(super) fn word(&mut self, name: &str, n: Option<i32>) {
        let number = n.unwrap_or(0);
        match name {
            "pngblip" => self.kind = Some(PictureKind::Png),
            "jpegblip" => self.kind = Some(PictureKind::Jpeg),
            "macpict" => self.kind = Some(PictureKind::Pict),
            "wmetafile" => self.kind = Some(PictureKind::Wmf),
            "emfblip" => self.kind = Some(PictureKind::Emf),
            "dibitmap" => self.kind = Some(PictureKind::Dib),
            "picw" => self.size[0] = n,
            "pich" => self.size[1] = n,
            "picwgoal" | "picwGoal" => self.goal[0] = n,
            "pichgoal" | "pichGoal" => self.goal[1] = n,
            "picscalex" => self.scale[0] = n,
            "picscaley" => self.scale[1] = n,
            "piccropt" => self.crop.top = number,
            "piccropr" => self.crop.right = number,
            "piccropb" => self.crop.bottom = number,
            "piccropl" => self.crop.left = number,
            _ => {}
        }
    }

    /// How large it is along one side where it stands, and what is cut off at both ends of that side.
    fn side(&self, side: usize, ends: [i32; 2]) -> (Option<Length>, [Length; 2]) {
        // What there is in a picture's own units: points in one of the Mac's, 1/100 mm in a metafile.
        let unit = match self.kind {
            Some(PictureKind::Pict) => Unit::POINT,
            Some(PictureKind::Wmf | PictureKind::Emf) => Unit::per_inch(2540),
            _ => Unit::per_inch(96),
        };
        let of = |n: Option<i32>, unit| n.filter(|&n| n > 0).map(|n| Length::new(n.into(), unit));
        let whole = of(self.goal[side], Unit::TWIP).or_else(|| of(self.size[side], unit));
        // Of whole percents the fraction is cut off: 0 is somewhere below 1.
        let thousandths = match self.scale[side] {
            Some(0) => 5,
            n => 10 * i64::from(n.filter(|&n| n > 0).unwrap_or(100)),
        };
        let ends = ends.map(|end| Length::twips(end.into()));
        // In whole twips, as the file has all its lengths, and so that twice the sum of three still fits when it is written.
        const MOST: i64 = i32::MAX as i64 / 8;
        let scaled = |length: Length| {
            Length::twips(length.scaled(thousandths, 1000).in_units(Unit::TWIP).clamp(-MOST, MOST))
        };
        let shown = whole.map(|whole| scaled(whole - ends[0] - ends[1]));
        (shown.filter(|&shown| shown > Length::ZERO), ends.map(scaled))
    }
}

impl Reader {
    pub(super) fn end_picture(&mut self) -> Result<(), Error> {
        let Some(mut build) = self.picture.take() else { return Ok(()) };
        let Some(kind) = build.kind.filter(|_| !build.data.is_empty()) else {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        };
        if self.state.chars.is_deleted {
            self.lose(What::Revision, How::Dropped);
            return Ok(());
        }
        let (width, [left, right]) = build.side(0, [build.crop.left, build.crop.right]);
        let (height, [top, bottom]) = build.side(1, [build.crop.top, build.crop.bottom]);
        if build.scale.contains(&Some(0)) {
            self.lose(What::Picture, How::Approximated);
        }
        let data = std::mem::take(&mut build.data);
        let description = build.description.filter(|text| !text.is_empty()).map(Arc::from);
        self.budget.memory(data.len() + size_of::<Picture>())?;
        let picture = PictureId(self.document.pictures.len() as u32);
        self.document.pictures.push(Picture { kind, data: Arc::from(data) });
        let crop = Sides { top, right, bottom, left };
        self.put_inline(InlineKind::Picture(PlacedPicture { picture, width, height, crop, description }))
    }
}
