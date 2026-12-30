//! Versions 2.1 and 3: one stretch of bytes, most of it packed. After a head come the fonts, the styles, the paragraphs with
//! everything that is in them, and at the end pictures and links.

mod boxes;
mod looks;
mod read;

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::zip::inflate;

use crate::bytes::{Reader, byte, long, word, words};
use crate::file::{INFO_ROOM, MARK_ROOM, PAPER_ROOM};

pub(crate) use read::read;

/// The code at the end of a paragraph.
const END: u16 = 13;
/// How long the look of a letter is, and how a paragraph stands.
const CHARS: usize = 31;
const PARAS: usize = 187;
/// How long the head of a paragraph is without the latter.
const PARAGRAPH: usize = 12;
/// What a file has for each line that a paragraph had on the screen.
const LINE: usize = 14;
/// How long the name of a font is.
const FONT: usize = 40;
/// What the end of the parts at the end of the file knows a part by.
const PICTURE: u32 = 1;
const LINKS: u32 = 3;
/// How long a link is.
pub(crate) const LINK: usize = 617;

/// The parts of a file, the packed ones unpacked.
pub(crate) struct Parts<'a> {
    pub(crate) paper: &'a [u8],
    pub(crate) info: &'a [u8],
    pub(crate) body: Cow<'a, [u8]>,
    pub(crate) is_whole: bool,
}

impl<'a> Parts<'a> {
    pub(crate) fn new(data: &'a [u8], budget: &mut Budget) -> Result<Parts<'a>, Error> {
        let mut reader = Reader::new(data);
        let mut part = |length: usize| reader.take(length).ok_or(Error::NotThisFormat);
        part(MARK_ROOM)?;
        let (paper, info) = (part(PAPER_ROOM)?, part(INFO_ROOM)?);
        // Lists of bookmarks and references are there: these are in the text too.
        let lists = reader.take(word(paper, 126).into());
        let rest = reader.rest();
        let (body, is_unpacked) = match byte(paper, 124) {
            0 => (Cow::Borrowed(rest), true),
            _ => {
                let (body, is_whole) = inflate(rest, budget)?;
                (Cow::Owned(body), is_whole)
            }
        };
        Ok(Parts { paper, info, body, is_whole: is_unpacked && lists.is_some() })
    }
}

/// What the unpacked part has.
#[derive(Debug, Default)]
pub(crate) struct Body<'a> {
    /// The names of the fonts, for each kind of letters.
    pub(crate) fonts: Vec<Vec<&'a [u8]>>,
    pub(crate) styles: Vec<Style<'a>>,
    pub(crate) paragraphs: Vec<Para<'a>>,
    /// The pictures in the file, by name.
    pub(crate) pictures: Vec<(&'a [u8], &'a [u8])>,
    /// Where boxes that are links go, in the order of these.
    pub(crate) links: Vec<&'a [u8]>,
    pub(crate) is_whole: bool,
}

/// A style, as the file has it.
#[derive(Debug)]
pub(crate) struct Style<'a> {
    pub(crate) name: &'a [u8],
    pub(crate) chars: &'a [u8],
    pub(crate) paras: &'a [u8],
}

/// A paragraph.
#[derive(Debug)]
pub(crate) struct Para<'a> {
    pub(crate) flags: u8,
    pub(crate) style: u8,
    /// How it stands.
    pub(crate) paras: &'a [u8],
    /// How its letters look, and from which one on another look begins.
    pub(crate) chars: Vec<(u16, &'a [u8])>,
    pub(crate) parts: Vec<Part<'a>>,
}

/// A part of what is in a paragraph.
#[derive(Debug)]
pub(crate) enum Part<'a> {
    /// Letters, two bytes each, and the number of the first.
    Text(u16, &'a [u8]),
    Control(Box<Control<'a>>),
}

/// Something else than a letter.
#[derive(Debug)]
pub(crate) struct Control<'a> {
    pub(crate) at: u16,
    pub(crate) code: u16,
    pub(crate) data: &'a [u8],
    /// What follows that, of some.
    pub(crate) more: &'a [u8],
    /// The texts in it.
    pub(crate) lists: Vec<Vec<Para<'a>>>,
}

/// How many letters a control counts for.
fn length(code: u16) -> usize {
    match code {
        7 => 42,
        8 => 48,
        22 => 12,
        23 => 5,
        24 | 25 => 3,
        26 => 123,
        28 => 32,
        30 | 31 => 2,
        _ => 4,
    }
}

struct Parser<'a, 'b> {
    reader: Reader<'a>,
    budget: &'b mut Budget,
    is_early: bool,
    /// It ends too soon, or is not as it should be: what comes after cannot be read.
    is_broken: bool,
}

/// Takes the unpacked part apart.
pub(crate) fn body<'a>(data: &'a [u8], is_early: bool, budget: &mut Budget) -> Result<Body<'a>, Error> {
    let mut parser = Parser { reader: Reader::new(data), budget, is_early, is_broken: false };
    let mut body = Body::default();
    parser.heads(&mut body)?;
    body.paragraphs = parser.list(&[], 0)?;
    parser.tail(&mut body)?;
    body.is_whole = !parser.is_broken;
    Ok(body)
}

impl<'a> Parser<'a, '_> {
    /// The next bytes. If they are not there, there is nothing more.
    fn take(&mut self, length: usize) -> &'a [u8] {
        let part = if self.is_broken { None } else { self.reader.take(length) };
        part.unwrap_or_else(|| {
            self.is_broken = true;
            &[]
        })
    }

    fn word(&mut self) -> u16 {
        word(self.take(2), 0)
    }

    fn long(&mut self) -> u32 {
        long(self.take(4), 0)
    }

    fn heads(&mut self, body: &mut Body<'a>) -> Result<(), Error> {
        for _ in 0..crate::looks::CLASSES {
            let names = usize::from(self.word());
            let names = self.take(names * FONT);
            self.budget.memory(names.len())?;
            body.fonts.push(names.as_chunks::<FONT>().0.iter().map(|name| &name[..]).collect());
        }
        let styles = self.word();
        self.budget.memory(usize::from(styles) * size_of::<Style>())?;
        for _ in 0..styles {
            let (name, chars, paras) = (self.take(20), self.take(CHARS), self.take(PARAS));
            if self.is_broken {
                break;
            }
            body.styles.push(Style { name, chars, paras });
        }
        Ok(())
    }

    /// Paragraphs up to an empty one. `paras` is how the one before them stands.
    fn list(&mut self, mut paras: &'a [u8], depth: usize) -> Result<Vec<Para<'a>>, Error> {
        self.budget.depth(depth)?;
        let mut list = Vec::new();
        loop {
            let head = self.take(PARAGRAPH);
            let first = self.take(CHARS);
            let count = word(head, 1);
            if count == 0 {
                return Ok(list);
            }
            if byte(head, 0) == 0 {
                paras = self.take(PARAS);
            }
            self.take(usize::from(word(head, 3)) * LINE);
            self.budget.work(usize::from(count) + CHARS)?;
            self.budget.memory(2 * size_of::<Para>())?;
            let mut chars = vec![(0, first)];
            if byte(head, 5) != 0 {
                for at in 0..count {
                    // 1: as the one before.
                    if self.take(1) == [1] || self.is_broken {
                        continue;
                    }
                    let look = self.take(CHARS);
                    if chars.last().is_some_and(|last| last.1 != look) && !self.is_broken {
                        self.budget.memory(2 * size_of::<(u16, &[u8])>())?;
                        chars.push((at, look));
                    }
                }
            }
            let mut para =
                Para { flags: byte(head, 6), style: byte(head, 11), paras, chars, parts: Vec::new() };
            self.parts(&mut para, count.into(), long(head, 7), depth)?;
            list.push(para);
        }
    }

    /// What is in a paragraph. `special` says which codes below 32 are more than a letter.
    fn parts(&mut self, para: &mut Para<'a>, count: usize, special: u32, depth: usize) -> Result<(), Error> {
        let mut at = 0;
        while at < count && !self.is_broken {
            let rest = self.reader.rest();
            let is_letter = |code: u16| code >= 32 || code == END || special & 1 << code == 0;
            let letters = words(rest).take(count - at).take_while(|&code| is_letter(code));
            let letters = letters.count();
            self.budget.memory(2 * size_of::<Part>())?;
            if letters > 0 {
                para.parts.push(Part::Text(at as u16, self.take(2 * letters)));
                at += letters;
                continue;
            }
            let code = self.word();
            let Some(control) = self.control(at as u16, code, para.paras, depth)? else { break };
            self.budget.memory(size_of::<Control>())?;
            para.parts.push(Part::Control(Box::new(control)));
            at += length(code);
        }
        Ok(())
    }

    /// A control, without its code. None if there is something else.
    fn control(
        &mut self,
        at: u16,
        code: u16,
        paras: &'a [u8],
        depth: usize,
    ) -> Result<Option<Control<'a>>, Error> {
        let mut control = Control { at, code, data: &[], more: &[], lists: Vec::new() };
        // Between the code and the same code again stands how long what follows is, or a number without meaning.
        let has_room = matches!(code, 0..=6 | 10..=12 | 14..=17 | 27 | 29);
        if !has_room {
            control.data = self.take(2 * length(code) - 4);
            self.is_broken |= self.word() != code;
            return Ok((!self.is_broken).then_some(control));
        }
        let room = self.long();
        self.is_broken |= self.word() != code;
        if self.is_broken {
            return Ok(None);
        }
        let mut lists = 1;
        match code {
            10 => {
                control.data = self.take(84);
                let cells = usize::from(word(control.data, 80));
                control.more = self.take(27 * cells);
                // The last is the text below or above it.
                lists = control.more.len() / 27 + 1;
            }
            11 if self.is_early => control.data = self.take(156),
            11 => {
                control.data = self.take(348);
                control.more = self.take(long(control.data, 0) as usize);
            }
            14 => (control.data, lists) = (self.take(84), 0),
            15 => control.data = self.take(8),
            16 => control.data = self.take(10),
            17 => control.data = self.take(14),
            _ => (control.data, lists) = (self.take(room as usize), 0),
        }
        self.budget.memory(lists * size_of::<Vec<Para>>())?;
        for _ in 0..lists {
            if self.is_broken {
                break;
            }
            control.lists.push(self.list(paras, depth + 1)?);
        }
        Ok(Some(control))
    }

    /// What comes after the text.
    fn tail(&mut self, body: &mut Body<'a>) -> Result<(), Error> {
        while !self.is_broken && !self.reader.rest().is_empty() {
            let (kind, length) = (self.long(), self.long());
            if (kind, length) == (0, 0) {
                break;
            }
            let data = self.take(length as usize);
            self.budget.work(16)?;
            self.budget.memory(64)?;
            match kind {
                PICTURE => {
                    if let Some((name, picture)) = data.split_at_checked(32) {
                        body.pictures.push((name, picture));
                    }
                }
                LINKS => {
                    self.budget.memory(data.len() / LINK * size_of::<&[u8]>())?;
                    body.links.extend(data.as_chunks::<LINK>().0.iter().map(|link| &link[..]));
                }
                // Objects of other programs, what is behind a presentation or a page, and the names of fields.
                _ => {}
            }
        }
        Ok(())
    }
}

/// The paragraphs in a box of a drawing, that stand there as they do in the file.
pub(crate) fn inner<'a>(
    data: &'a [u8],
    is_early: bool,
    depth: usize,
    budget: &mut Budget,
) -> Result<(Vec<Para<'a>>, bool), Error> {
    let mut parser = Parser { reader: Reader::new(data), budget, is_early, is_broken: false };
    let list = parser.list(&[], depth)?;
    Ok((list, !parser.is_broken))
}
