//! The parts of a file: sections of lines before the text, the text, and pictures behind it.
//!
//! A section is a line with its name between brackets. What it says is on the lines after it, one tab further in, and so are the
//! sections within it.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};

use crate::codes::{Cursor, number};

/// What each file begins with.
const START: &[u8] = b"[ver]";
/// What the text begins with, and the list of the pictures.
const TEXT: &[u8] = b"[edoc]";
const EMBEDDED: &[u8] = b"[Embedded]";
/// What the files of Word Pro begin with, which came after Ami Pro.
const WORD_PRO: &[u8] = b"WordPro";

/// Sections stand no further in than this. The program's own come to five.
const DEEPEST: usize = 8;

/// A file, of which only the start has been looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// Whether a file is a document of Ami Pro. Its style sheets and its macros begin the same way.
pub fn is_amipro(data: &[u8]) -> bool {
    version(data).is_some()
}

/// Whether a file is a document of Word Pro, the program that came after Ami Pro. This library does not read those.
pub fn is_word_pro(data: &[u8]) -> bool {
    data.starts_with(WORD_PRO)
}

/// The number on the line below the first one.
fn version(data: &[u8]) -> Option<i64> {
    let line = data.strip_prefix(START)?;
    let line = &line[line.iter().take(2).take_while(|byte| matches!(byte, b'\r' | b'\n')).count()..];
    let digits = line.strip_prefix(b"\t")?;
    digits.first()?.is_ascii_digit().then(|| number(digits))
}

impl<'a> File<'a> {
    /// Takes a file, and looks whether it is one of Ami Pro.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if is_word_pro(data) {
            return Err(Error::UnsupportedVersion);
        }
        match version(data) {
            Some(1..=4) => Ok(File { data: Cow::Borrowed(data) }),
            Some(_) => Err(Error::UnsupportedVersion),
            None => Err(Error::NotThisFormat),
        }
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// The file with bytes of its own.
    pub fn into_owned(self) -> File<'static> {
        File { data: Cow::Owned(self.data.into_owned()) }
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }

    /// Finds the parts.
    pub(crate) fn parts(&self, budget: &mut Budget) -> Result<Parts<'_>, Error> {
        let data = &self.data[..];
        budget.work(data.len())?;
        let is_text = |&(_, line): &(usize, &[u8])| line == TEXT;
        let Some((at, _)) = Lines { data, at: 0 }.find(is_text) else { return Err(Error::NoText) };
        let mut text = Lines { data, at };
        text.next();
        let set = character_set(&data[..at]);
        let mut parts =
            Parts { set, nodes: Vec::new(), text: Cursor::new(data, text.at, set), objects: Vec::new() };
        parts.nodes = Head { lines: Lines { data: &data[..at], at: 0 }, set, budget }.nodes()?;
        parts.objects = objects(data, text.at, budget)?;
        Ok(parts)
    }
}

/// What is in a file.
pub(crate) struct Parts<'a> {
    /// The number of its set of characters.
    pub(crate) set: u16,
    /// The sections before the text.
    pub(crate) nodes: Vec<Node<'a>>,
    /// The start of the text.
    pub(crate) text: Cursor<'a>,
    /// The pictures behind the text.
    pub(crate) objects: Vec<Object<'a>>,
}

/// A section.
#[derive(Clone, Debug, Default)]
pub(crate) struct Node<'a> {
    pub(crate) name: &'a [u8],
    /// What its lines say.
    pub(crate) values: Vec<&'a [u8]>,
    /// The sections within it.
    pub(crate) nodes: Vec<Node<'a>>,
    /// Its lines after those sections.
    pub(crate) after: Vec<&'a [u8]>,
    /// Where its text starts, if it has one.
    pub(crate) text: Option<Cursor<'a>>,
    /// The cells of a table.
    pub(crate) cells: Vec<Cell<'a>>,
}

/// A cell of a table as the file has it.
#[derive(Clone, Debug)]
pub(crate) struct Cell<'a> {
    pub(crate) values: [i64; 12],
    pub(crate) text: Option<Cursor<'a>>,
}

impl Cell<'_> {
    /// Which frame stands in it, if one does.
    pub(crate) fn frame(&self) -> Option<i64> {
        (self.values[10] == 1).then_some(self.values[11])
    }
}

/// A picture behind the text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Object<'a> {
    pub(crate) number: i64,
    /// Its file. None if that is somewhere else, or if the list says a place where it cannot be.
    pub(crate) data: Option<&'a [u8]>,
    /// How it looked on the screen.
    pub(crate) snapshot: Option<&'a [u8]>,
}

impl<'a> Node<'a> {
    /// The number on one of its lines, 0 if there is none.
    pub(crate) fn number(&self, line: usize) -> i64 {
        self.values.get(line).map_or(0, |line| number(line))
    }

    /// The words on one of its lines.
    pub(crate) fn words(&self, line: usize) -> &'a [u8] {
        self.values.get(line).copied().unwrap_or_default()
    }

    pub(crate) fn child(&self, name: &str) -> Option<&Node<'a>> {
        find(&self.nodes, name)
    }
}

/// The first section with this name.
pub(crate) fn find<'n, 'a>(nodes: &'n [Node<'a>], name: &str) -> Option<&'n Node<'a>> {
    nodes.iter().find(|node| node.name == name.as_bytes())
}

/// The lines of a file, each with its place.
#[derive(Clone)]
struct Lines<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Iterator for Lines<'a> {
    type Item = (usize, &'a [u8]);

    fn next(&mut self) -> Option<(usize, &'a [u8])> {
        let from = self.at;
        let rest = self.data.get(from..).filter(|rest| !rest.is_empty())?;
        let long = rest.iter().position(|byte| matches!(byte, b'\r' | b'\n')).unwrap_or(rest.len());
        let is_long = rest.get(long..long + 2) == Some(b"\r\n");
        self.at = (from + long + 1 + usize::from(is_long)).min(self.data.len());
        Some((from, &rest[..long]))
    }
}

/// The set of characters that a file says it is in.
fn character_set(head: &[u8]) -> u16 {
    let mut lines = Lines { data: head, at: 0 }.map(|(_, line)| line);
    if !lines.any(|line| line == b"[charset]") {
        return 1252;
    }
    let Some(name) = lines.nth(1) else { return 1252 };
    let has = |word: &str| name.windows(word.len()).any(|part| part == word.as_bytes());
    let sets = [
        ("1250", 1250),
        ("1251", 1251),
        ("1253", 1253),
        ("1254", 1254),
        ("BIG5", 950),
        ("SHIFTJIS", 932),
        ("GB2312", 936),
        ("HANGEUL", 949),
    ];
    sets.into_iter().find(|(word, _)| has(word)).map_or(1252, |(_, set)| set)
}

/// The name of a section, if a line is one.
fn name(line: &[u8]) -> Option<&[u8]> {
    let name = line.strip_prefix(b"[")?.strip_suffix(b"]")?;
    let is_name = !name.is_empty() && name.iter().all(|byte| byte.is_ascii_alphanumeric());
    is_name.then_some(name)
}

/// Reads the sections before the text.
struct Head<'a, 'b> {
    lines: Lines<'a>,
    set: u16,
    budget: &'b mut Budget,
}

impl<'a> Head<'a, '_> {
    fn nodes(&mut self) -> Result<Vec<Node<'a>>, Error> {
        let mut done = Vec::new();
        // The sections that are open, each with how far in it stands.
        let mut open: Vec<(usize, Node<'a>)> = Vec::new();
        while let Some((_, line)) = self.lines.next() {
            let depth = line.iter().take(DEEPEST).take_while(|&&byte| byte == b'\t').count();
            let line = &line[depth..];
            let Some(name) = name(line) else {
                while open.len() > 1 && open.last().is_some_and(|(at, _)| *at >= depth) {
                    close(&mut open, &mut done);
                }
                if let Some((_, node)) = open.last_mut().filter(|_| depth > 0) {
                    // Twice that of a line, as a list that grows takes.
                    self.budget.memory(2 * size_of::<&[u8]>())?;
                    let lines = if node.nodes.is_empty() { &mut node.values } else { &mut node.after };
                    lines.push(line);
                }
                continue;
            };
            while open.last().is_some_and(|(at, _)| *at >= depth) {
                close(&mut open, &mut done);
            }
            self.budget.memory(2 * size_of::<Node<'a>>())?;
            let mut node = Node { name, ..Node::default() };
            match name {
                b"txt" => node.text = Some(self.text()?),
                b"data" => node.cells = self.cells()?,
                _ => {}
            }
            open.push((depth, node));
        }
        while !open.is_empty() {
            close(&mut open, &mut done);
        }
        Ok(done)
    }

    /// The text that starts here, which this goes past.
    fn text(&mut self) -> Result<Cursor<'a>, Error> {
        let text = Cursor::new(self.lines.data, self.lines.at, self.set);
        let mut end = text;
        end.skip();
        self.budget.work(end.steps())?;
        self.lines.at = end.at();
        // The end of the line.
        self.lines.next();
        Ok(text)
    }

    /// The cells of a table: a line with numbers for each, its text, and what it is worked out from.
    fn cells(&mut self) -> Result<Vec<Cell<'a>>, Error> {
        const FORMULA: i64 = 64;
        let mut cells = Vec::new();
        loop {
            let mut ahead = self.lines.clone();
            let Some((_, line)) = ahead.next() else { break };
            let line = line.trim_ascii_start();
            if name(line).is_some() {
                break;
            }
            self.lines = ahead;
            if line.is_empty() {
                continue;
            }
            let mut values = [0; 12];
            for (value, word) in values.iter_mut().zip(line.split(|&byte| byte == b' ')) {
                *value = number(word);
            }
            let text = if values[7] != 0 { Some(self.text()?) } else { None };
            if values[2] & FORMULA != 0 {
                self.text()?;
            }
            self.budget.memory(2 * size_of::<Cell<'a>>())?;
            cells.push(Cell { values, text });
        }
        Ok(cells)
    }
}

/// Puts the innermost open section in the one around it.
fn close<'a>(open: &mut Vec<(usize, Node<'a>)>, done: &mut Vec<Node<'a>>) {
    if let Some((_, node)) = open.pop() {
        match open.last_mut() {
            Some((_, around)) => around.nodes.push(node),
            None => done.push(node),
        }
    }
}

/// The pictures behind the text, by the list at the end of the file. Its last line says where that list is.
fn objects<'a>(data: &'a [u8], from: usize, budget: &mut Budget) -> Result<Vec<Object<'a>>, Error> {
    let end = data.trim_ascii_end();
    let digits = end.iter().rev().take_while(|byte| byte.is_ascii_digit()).count();
    let said = number(&end[end.len() - digits..]);
    let mut at = usize::try_from(said).unwrap_or(0);
    if !data.get(at..).is_some_and(|rest| rest.starts_with(EMBEDDED)) {
        // It went wrong when somebody changed the ends of the lines, or the file has lost some of its bytes.
        let found = data[from..].windows(EMBEDDED.len()).rposition(|part| part == EMBEDDED);
        budget.work(data.len() - from)?;
        let Some(found) = found else { return Ok(Vec::new()) };
        at = from + found;
    }
    let mut objects = Vec::new();
    for (_, line) in (Lines { data, at }).skip(1) {
        let mut words = line.split(|&byte| byte == b' ').filter(|word| !word.is_empty());
        // After its number comes the end of the name that it would have as a file.
        let (Some(first), Some(_)) = (words.next(), words.next()) else { continue };
        let mut place = || words.next().and_then(|word| usize::try_from(number(word)).ok()).unwrap_or(0);
        let mut bytes = || {
            let (start, length) = (place(), place());
            start.checked_add(length).and_then(|end| data.get(start..end)).filter(|bytes| !bytes.is_empty())
        };
        budget.memory(2 * size_of::<Object<'a>>())?;
        objects.push(Object { number: number(first), data: bytes(), snapshot: bytes() });
    }
    Ok(objects)
}

#[cfg(test)]
mod tests {
    use docmeleon_core::Limits;

    use super::*;

    const DATA: &[u8] = b"[ver]\r\n\t4\r\n[charset]\r\n\t82\r\n\tCHINESEBIG5 (Windows)\r\n[tag]\r\n\tBody\r\n\t2\r\n\
        \t[fnt]\r\n\t\tArial\r\n\t\t240\r\n\tNext\r\n\t0\r\n[frm]\r\n\t1\r\n\t[txt]\r\nIn<:F\r\n[fnt]\r\n>\r\n\r\n>\r\n\
        \t[tbl]\r\n\t\t1 2\r\n\t\t[data]\r\n\t\t\t 0 0 64 0 0 0 1 1\r\n12\r\n\r\n>\r\n6+6\r\n\r\n>\r\n\t\t\t 0 1 0\r\n\t\t[e]\r\n\
        \t[tble]\r\n[edoc]\r\nText\r\n\r\n>\r\nBM[Embedded]\r\n7 .bmp 0 5 0 0\r\n8 .sdw 9999 1 1 3\r\n00000009\r\n";

    #[test]
    fn sections_within_sections() {
        let file = File::parse(DATA).unwrap();
        assert_eq!(file.to_bytes(), DATA);
        let mut budget = Budget::new(&Limits::default());
        let parts = file.parts(&mut budget).unwrap();
        assert_eq!(parts.set, 950);
        let names: Vec<_> = parts.nodes.iter().map(|node| str::from_utf8(node.name).unwrap()).collect();
        assert_eq!(names, ["ver", "charset", "tag", "frm"]);
        let tag = &parts.nodes[2];
        assert_eq!(
            (tag.words(0), tag.number(1), &tag.after[..]),
            (&b"Body"[..], 2, &[&b"Next"[..], b"0"][..])
        );
        assert_eq!(tag.child("fnt").map(|font| (font.words(0), font.number(1))), Some((&b"Arial"[..], 240)));
        let frame = &parts.nodes[3];
        let mut text = frame.child("txt").and_then(|node| node.text).unwrap();
        assert_eq!((text.paragraph(), text.next()), (Some(None), crate::codes::Code::Text(b"In")));
        let cells = &frame.child("tbl").unwrap().child("data").unwrap().cells;
        assert_eq!((cells.len(), cells[1].values[..3].to_vec()), (2, vec![0, 1, 0]));
        assert!(cells[0].text.is_some() && cells[1].text.is_none());
        let objects: Vec<_> = parts.objects.iter().map(|object| (object.number, object.data)).collect();
        assert_eq!(objects, [(7, Some(&b"[ver]"[..])), (8, None)]);
        assert_eq!(parts.objects[1].snapshot, Some(&b"ver"[..]));
    }

    #[test]
    fn what_is_no_document() {
        assert_eq!(File::parse(b"WordPro\r\xfb"), Err(Error::UnsupportedVersion));
        assert_eq!(File::parse(b"[ver]\n\t7\n"), Err(Error::UnsupportedVersion));
        assert_eq!(File::parse(b"[ver]\n4\n"), Err(Error::NotThisFormat));
        assert!(is_amipro(b"[ver]\r\t4\r") && !is_amipro(b"[vers]"));
        let file = File::parse(b"[ver]\n\t4\n[tag]\n\tA\n").unwrap();
        assert!(matches!(file.parts(&mut Budget::new(&Limits::default())), Err(Error::NoText)));
    }
}
