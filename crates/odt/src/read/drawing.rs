//! Pictures, and what else is drawn: frames with text, objects of other programs, shapes.

use std::sync::Arc;

use docmeleon_core::{Error, How, Length, What};
use docmeleon_packing::xml::{self, Element, Event, Xml};
use docmeleon_text::{
    Block, Field, FieldKind, InlineKind, Paragraph, Picture, PictureId, PictureKind, PlacedPicture, Sides,
};

use super::Reader;
use super::story::{Flow, Line, Looks};
use crate::names::Of;
use crate::{picture, units};

/// What a frame shows, as far as it is known.
#[derive(Default)]
struct Frame {
    picture: Option<PictureId>,
    has_text: bool,
    has_object: bool,
    /// The letters of a formula.
    formula: String,
    description: Option<Arc<str>>,
}

impl<'a> Reader<'a> {
    /// Something that is drawn, in a paragraph or on a page.
    pub(super) fn drawing(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        line: &mut Line,
        looks: &Looks,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.enter()?;
        match element.name {
            "frame" => self.frame(xml, element, line, looks, flow)?,
            "a" => {
                // A picture that is a link.
                let address = element.get_in(Of::Xlink, "href").unwrap_or_default().to_owned();
                let before = std::mem::take(&mut line.inlines);
                self.inlines(xml, line, looks, flow)?;
                let result = std::mem::replace(&mut line.inlines, before);
                if address.is_empty() {
                    line.inlines.extend(result);
                } else {
                    line.put(InlineKind::Field(Field { kind: FieldKind::Link(address), result }), looks);
                }
            }
            _ => {
                // A shape, of which only the text is left.
                self.lose(What::Object, How::Dropped);
                self.shape(xml, line, looks, flow)?;
            }
        }
        self.leave();
        Ok(())
    }

    /// The text in a shape, or in a group of them.
    fn shape(
        &mut self,
        xml: &mut Xml<'a, Of>,
        line: &mut Line,
        looks: &Looks,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        self.enter()?;
        let kept = flow.go_in();
        while let Some(event) = xml.next() {
            match event {
                Event::Start(inner) if inner.is(Of::Text, "p") || inner.is(Of::Text, "list") => {
                    let mut blocks = Vec::new();
                    self.block(xml, &inner, &mut blocks, flow)?;
                    // An empty line is there in most shapes, and says nothing.
                    line.boxes.extend(blocks.into_iter().filter(|block| !is_empty(block)));
                }
                Event::Start(inner) if inner.is(Of::Draw, "frame") => {
                    self.frame(xml, &inner, line, looks, flow)?
                }
                Event::Start(inner) if inner.of == Of::Draw => self.shape(xml, line, looks, flow)?,
                Event::Start(_) => xml.skip(),
                Event::End => break,
                Event::Text(_) => {}
            }
        }
        flow.go_out(kept);
        self.leave();
        Ok(())
    }

    fn frame(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
        line: &mut Line,
        looks: &Looks,
        flow: &mut Flow,
    ) -> Result<(), Error> {
        let mut frame = Frame::default();
        while let Some(event) = xml.next() {
            let inner = match event {
                Event::Start(inner) => inner,
                Event::End => break,
                Event::Text(_) => continue,
            };
            match (inner.of, inner.name) {
                // Of some pictures that show the same, the first that a document can have, and one of lines and
                // curves in SVG only if there is no other: few formats have a place for that.
                (Of::Draw, "image") if frame.picture.is_none_or(|id| self.is_svg(id)) => {
                    let picture =
                        self.image(xml, &inner)?.filter(|id| !self.is_svg(*id) || frame.picture.is_none());
                    frame.picture = picture.or(frame.picture);
                }
                (Of::Draw, "text-box") => {
                    let kept = flow.go_in();
                    self.blocks(xml, &mut line.boxes, flow)?;
                    flow.go_out(kept);
                    frame.has_text = true;
                }
                (Of::Table, "table") => {
                    let kept = flow.go_in();
                    self.block(xml, &inner, &mut line.boxes, flow)?;
                    flow.go_out(kept);
                    frame.has_text = true;
                }
                (Of::Draw, "object" | "object-ole" | "applet" | "plugin" | "floating-frame") => {
                    frame.has_object = true;
                    let name = inner.get_in(Of::Xlink, "href").unwrap_or_default().to_owned();
                    frame.formula = self.formula(xml, &name)?;
                }
                (Of::Svg, "desc" | "title") => {
                    let is_longer = inner.name == "desc";
                    let text: String = xml.text().chars().filter(|c| !c.is_control()).collect();
                    self.budget.memory(text.len())?;
                    if !text.is_empty() && (is_longer || frame.description.is_none()) {
                        frame.description = Some(text.into());
                    }
                }
                _ => xml.skip(),
            }
        }
        let is_in_line = element.get_in(Of::Text, "anchor-type") == Some("as-char");
        if frame.has_text {
            self.lose(What::Object, How::Replaced);
        }
        if frame.has_object && !frame.formula.is_empty() {
            self.lose(What::Object, How::Approximated);
            let kind = InlineKind::Text(std::mem::take(&mut frame.formula));
            line.put(kind, looks);
            return Ok(());
        }
        match frame.picture {
            Some(id) => {
                // What stood beside the text, or behind it, now is in it; and what is in it, now stands on the line.
                if !is_in_line || !self.is_on_line(element) {
                    self.lose(What::Picture, How::Approximated);
                }
                if frame.has_object {
                    self.lose(What::Object, How::Replaced);
                }
                let placed = self.placed(element, id, frame.description);
                line.put(InlineKind::Picture(placed), looks);
            }
            None if frame.has_object => self.lose(What::Object, How::Dropped),
            None if !frame.has_text => self.lose(What::Picture, How::Dropped),
            None => {}
        }
        Ok(())
    }

    /// Whether the lower edge of a frame in the text is where the letters stand.
    fn is_on_line(&self, element: &Element<Of>) -> bool {
        let style = element.get("style-name");
        let from = self.graphic(style, |said| said.get("vertical-rel").map(str::to_owned));
        let place = self.graphic(style, |said| said.get("vertical-pos").map(str::to_owned));
        let length = |name: &str| element.get_in(Of::Svg, name).and_then(units::length);
        let is_there = match place.as_deref() {
            None | Some("top") => true,
            Some("from-top") => {
                let below = length("y").unwrap_or_default() + length("height").unwrap_or_default();
                below.max(-below) < Length::points(1)
            }
            _ => false,
        };
        is_there && from.is_none_or(|from| from == "baseline")
    }

    /// The picture's size and what is cut off.
    fn placed(
        &mut self,
        element: &Element<Of>,
        id: PictureId,
        description: Option<Arc<str>>,
    ) -> PlacedPicture {
        let size = |name: &str| {
            element.get_in(Of::Svg, name).and_then(units::length).filter(|size| *size > Length::ZERO)
        };
        let (width, height) = (size("width"), size("height"));
        let mut placed = PlacedPicture { width, height, description, ..PlacedPicture::new(id) };
        let clip = self.graphic(element.get("style-name"), |said| said.get_in(Of::Fo, "clip").map(clip));
        let Some(cut) = clip.flatten() else { return placed };
        let natural =
            self.document.pictures.get(id.0 as usize).and_then(|p| picture::natural_size(p.kind, &p.data));
        let Some((of_width, of_height)) = natural else {
            // It is cut in parts of a size that is not known.
            self.lose(What::Picture, How::Approximated);
            return placed;
        };
        // The file says it in the picture's own size, and the document in the size that it has here.
        let scaled = |cut: Length, shown: Option<Length>, own: Length, both: Length| {
            let left = (own - both).max(Length::from_smallest(1));
            shown.map_or(cut, |shown| cut.scaled(shown.smallest(), left.smallest()))
        };
        placed.crop = Sides {
            top: scaled(cut.top, height, of_height, cut.top + cut.bottom),
            right: scaled(cut.right, width, of_width, cut.left + cut.right),
            bottom: scaled(cut.bottom, height, of_height, cut.top + cut.bottom),
            left: scaled(cut.left, width, of_width, cut.left + cut.right),
        };
        placed
    }

    fn image(
        &mut self,
        xml: &mut Xml<'a, Of>,
        element: &Element<'a, Of>,
    ) -> Result<Option<PictureId>, Error> {
        let name = element.get_in(Of::Xlink, "href").unwrap_or_default();
        let name = name.trim_start_matches("./").to_owned();
        let kind = element.get("mime-type").or_else(|| element.get_in(Of::LibreOffice, "mime-type"));
        let called = kind.map(str::to_owned);
        let mut data = None;
        while let Some(event) = xml.next() {
            match event {
                Event::Start(inner) if inner.is(Of::Office, "binary-data") => {
                    let text = xml.text();
                    self.budget.work(text.len())?;
                    self.budget.memory(text.len())?;
                    data = Some(from_base64(&text));
                }
                Event::Start(_) => xml.skip(),
                Event::End => break,
                Event::Text(_) => {}
            }
        }
        if data.is_none() && !name.is_empty() {
            if let Some(id) = self.known_pictures.get(&name) {
                return Ok(*id);
            }
            data = match self.package.and_then(|zip| zip.part(&name, &mut self.budget).transpose()) {
                Some(part) => Some(part?.data.into_owned()),
                None => None,
            };
        }
        let data = data.unwrap_or_default();
        let called = if name.contains('.') { &name } else { called.as_ref().unwrap_or(&name) };
        let id = match picture::from_file(&data, called) {
            Some((kind, data)) => {
                self.budget.memory(data.len() + size_of::<Picture>())?;
                self.document.pictures.push(Picture { kind, data: data.into() });
                Some(PictureId(self.document.pictures.len() as u32 - 1))
            }
            None => None,
        };
        if !name.is_empty() {
            self.known_pictures.insert(name, id);
        }
        Ok(id)
    }

    fn is_svg(&self, id: PictureId) -> bool {
        self.document.pictures.get(id.0 as usize).is_some_and(|picture| picture.kind == PictureKind::Svg)
    }

    /// The letters of a formula, if an object is one: in the file itself, or in a part of the package.
    fn formula(&mut self, xml: &mut Xml<'a, Of>, name: &str) -> Result<String, Error> {
        let mut out = String::new();
        while let Some(event) = xml.next() {
            match event {
                Event::Start(inner) if inner.is(Of::Math, "math") => {
                    let start = xml.place();
                    letters_of_formula(xml, &mut out);
                    self.budget.memory(xml.place() - start)?;
                }
                Event::Start(_) => xml.skip(),
                Event::End => break,
                Event::Text(_) => {}
            }
        }
        let part = format!("{}/content.xml", name.trim_start_matches("./").trim_end_matches('/'));
        if out.is_empty()
            && !name.is_empty()
            && let Some(zip) = self.package.filter(|zip| zip.has(&part))
            && let Some(part) = zip.part(&part, &mut self.budget)?
        {
            let text = xml::decode(&part.data);
            self.budget.memory(text.len())?;
            let mut xml = Xml::<Of>::new(&text);
            if let Some(Event::Start(first)) = xml.next()
                && first.is(Of::Math, "math")
            {
                letters_of_formula(&mut xml, &mut out);
            }
        }
        Ok(out)
    }
}

/// All letters of a formula in the order in which they stand, without what a program wrote beside it for itself.
fn letters_of_formula(xml: &mut Xml<Of>, out: &mut String) {
    let depth = xml.depth();
    while xml.depth() >= depth
        && let Some(event) = xml.next()
    {
        match event {
            Event::Start(inner) if matches!(inner.name, "annotation" | "annotation-xml") => xml.skip(),
            Event::Text(text) => out.extend(text.trim().chars().filter(|c| !c.is_control())),
            _ => {}
        }
    }
}

fn is_empty(block: &Block) -> bool {
    matches!(block, Block::Paragraph(Paragraph { inlines, label: None, .. }) if inlines.is_empty())
}

/// "rect(0in, 0.1in, 0in, 0.1in)": what is cut off above, at the right, below and at the left. Nothing for a picture that is whole.
fn clip(text: &str) -> Option<Sides<Length>> {
    let inside = text.trim().strip_prefix("rect(")?.strip_suffix(')')?;
    let mut sides = inside
        .split([',', ' '])
        .filter(|side| !side.is_empty())
        .map(|side| units::length(side).unwrap_or_default());
    let sides =
        Sides { top: sides.next()?, right: sides.next()?, bottom: sides.next()?, left: sides.next()? };
    (sides != Sides::default()).then_some(sides)
}

fn from_base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for b in text.bytes() {
        let six = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = bits << 6 | u32::from(six);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_things() {
        assert_eq!(from_base64("aGVs\n bG8="), b"hello");
        assert_eq!(from_base64("=="), b"");
        let sides = clip("rect(0in, 0.5in, 0in, -1in)").unwrap();
        assert_eq!((sides.right, sides.left), (Length::points(36), Length::points(-72)));
        assert_eq!(clip("rect(0in 0.5in 0in 1in)").unwrap().left, Length::points(72));
        assert_eq!((clip("auto"), clip("rect(0in, 0in, 0in, 0in)")), (None, None));
    }
}
