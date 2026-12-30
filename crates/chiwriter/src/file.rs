//! The two layers of brackets and text of a file.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

/// What a file of versions 1 to 3 begins with.
const OLD: &[u8] = b"\\1cw";
/// What one of version 4 begins with.
const NEW: &[u8] = b"(CHIWRITER ";
/// Where a file of DOS can end before its bytes do.
const END: u8 = 0x1a;

/// A document of ChiWriter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// A list in brackets, in a file of version 4: `(ALIGN C)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node<'a> {
    /// Where it begins.
    pub place: usize,
    /// Its name, in capitals.
    pub name: &'a [u8],
    /// What it holds.
    pub parts: Vec<Part<'a>>,
}

/// Something in a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// Text, and where it begins. A backslash stands before a bracket or another backslash in it, and before the letter of a code.
    Text(usize, &'a [u8]),
    /// Another list.
    Node(Node<'a>),
}

/// Whether the bytes are those of a document of ChiWriter.
pub fn is_chiwriter(data: &[u8]) -> bool {
    data.starts_with(OLD) && matches!(data.get(OLD.len()), Some(b' ' | b'\r' | b'\n'))
        || data.strip_prefix(NEW).is_some_and(|rest| rest.first().is_some_and(u8::is_ascii_digit))
}

impl<'a> File<'a> {
    /// Takes the bytes of a file.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_chiwriter(data) { Ok(File { data: data.into() }) } else { Err(Error::NotThisFormat) }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> &[u8] {
        &self.data
    }

    /// The same without the bytes that it was read from.
    pub fn into_owned(self) -> File<'static> {
        File { data: self.data.into_owned().into() }
    }

    /// Whether it is of version 4, and is made of lists.
    pub fn has_nodes(&self) -> bool {
        self.data.starts_with(NEW)
    }

    /// The lines of a file of versions 1 to 3, each with where it begins.
    pub fn lines(&self) -> impl Iterator<Item = (usize, &[u8])> {
        let text = self.data.split(|&byte| byte == END).next().unwrap_or_default();
        // Nothing comes after the end of the last one.
        let text = text.strip_suffix(b"\n").unwrap_or(text);
        let mut place = 0;
        text.split(|&byte| byte == b'\n').map(move |line| {
            let at = place;
            place += line.len() + 1;
            (at, line.strip_suffix(b"\r").unwrap_or(line))
        })
    }

    /// The lists of a file of version 4, and the place where the file is broken, if there is one.
    pub fn nodes(&self, budget: &mut Budget) -> Result<(Vec<Node<'_>>, Option<usize>), Error> {
        let data = &*self.data;
        let mut roots = Vec::new();
        // Those that did not end yet.
        let mut open: Vec<Node<'_>> = Vec::new();
        let mut broken = None;
        let mut at = 0;
        while let Some(&byte) = data.get(at) {
            match byte {
                b'(' => {
                    let len = data[at + 1..].iter().take_while(|byte| byte.is_ascii_uppercase()).count();
                    let from = at + 1 + len;
                    budget.memory(size_of::<Part<'_>>())?;
                    budget.depth(open.len())?;
                    open.push(Node { place: at, name: &data[at + 1..from], parts: Vec::new() });
                    // One blank stands between the name and what follows.
                    at = from + usize::from(matches!(data.get(from), Some(b' ')));
                }
                b')' => {
                    match open.pop() {
                        Some(node) => match open.last_mut() {
                            Some(outer) => outer.parts.push(Part::Node(node)),
                            None => roots.push(node),
                        },
                        None => broken = broken.or(Some(at)),
                    }
                    at += 1;
                }
                END if open.is_empty() => break,
                _ => {
                    let from = at;
                    while let Some(byte) = data.get(at).filter(|byte| !matches!(byte, b'(' | b')')) {
                        at += if *byte == b'\\' { 2 } else { 1 };
                    }
                    at = at.min(data.len());
                    if let Some(outer) = open.last_mut() {
                        budget.memory(size_of::<Part<'_>>())?;
                        outer.parts.push(Part::Text(from, &data[from..at]));
                    }
                }
            }
        }
        if !open.is_empty() {
            broken = broken.or(Some(data.len()));
        }
        while let Some(node) = open.pop() {
            match open.last_mut() {
                Some(outer) => outer.parts.push(Part::Node(node)),
                None => roots.push(node),
            }
        }
        Ok((roots, broken))
    }
}

impl<'a> Node<'a> {
    /// The lists in it.
    pub fn nodes(&self) -> impl Iterator<Item = &Node<'a>> {
        self.parts.iter().filter_map(|part| if let Part::Node(node) = part { Some(node) } else { None })
    }

    /// The first list with a name.
    pub fn node(&self, name: &[u8]) -> Option<&Node<'a>> {
        self.nodes().find(|node| node.name == name)
    }

    /// The words of its own text.
    pub fn words(&self) -> impl Iterator<Item = &'a [u8]> {
        let texts = self
            .parts
            .iter()
            .filter_map(|part| if let Part::Text(_, text) = part { Some(*text) } else { None });
        texts.flat_map(|text| text.split(u8::is_ascii_whitespace)).filter(|word| !word.is_empty())
    }

    /// Its own text, if it has any.
    pub fn text(&self) -> &'a [u8] {
        match self.parts.first() {
            Some(Part::Text(_, text)) => text.trim_ascii(),
            _ => &[],
        }
    }

    /// A whole number among its words.
    pub fn number(&self, at: usize) -> Option<i32> {
        std::str::from_utf8(self.words().nth(at)?).ok()?.parse().ok()
    }
}
