//! The XML in the parts of today's documents: read one tag at a time, or a small piece as a whole.
//!
//! As much of XML as such files use: UTF-8, UTF-16 or the character set that it says it has, and no definitions of their own. A file that breaks its rules is read as
//! far as it makes sense, and [`Xml::is_broken`] says so. A file's own names for its vocabularies are resolved here; what they
//! are is a [`Vocabulary`] of the format.

use std::borrow::Cow;
use std::fmt::Debug;

use encoding_rs::Encoding;

/// Elements within elements beyond this many are left out.
const DEEPEST: usize = 512;
/// The same in a [`Node`], and how many elements one may have.
const DEEPEST_NODE: usize = 40;
const MOST_NODES: usize = 20_000;
/// Names for vocabularies that hold at one place; more are not looked at.
const MOST_PREFIXES: usize = 500;

/// The vocabularies that a format knows.
pub trait Vocabulary: Copy + Debug + PartialEq {
    /// That of names without one.
    const NONE: Self;

    /// The one with this address; [`Vocabulary::NONE`] for an empty one, and one for all that are not known.
    fn of(address: &str) -> Self;

    /// What a prefix means in a file that does not say it.
    fn usual(prefix: &str) -> Self;
}

/// An attribute.
#[derive(Clone, Debug, PartialEq)]
pub struct Attribute<'a, V> {
    /// Its vocabulary: that of names without one if it has no prefix.
    pub of: V,
    /// Its name.
    pub name: &'a str,
    /// Its value.
    pub value: Cow<'a, str>,
}

/// The start of an element.
#[derive(Clone, Debug, PartialEq)]
pub struct Element<'a, V> {
    /// Its vocabulary.
    pub of: V,
    /// Its name.
    pub name: &'a str,
    /// Its attributes, but for those that name vocabularies.
    pub attributes: Vec<Attribute<'a, V>>,
}

impl<V: Vocabulary> Element<'_, V> {
    /// Whether it is this one.
    pub fn is(&self, of: V, name: &str) -> bool {
        self.of == of && self.name == name
    }

    /// An attribute of the element's own vocabulary, with or without a prefix.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.get_in(self.of, name).or_else(|| self.get_in(V::NONE, name))
    }

    /// An attribute of a vocabulary.
    pub fn get_in(&self, of: V, name: &str) -> Option<&str> {
        self.attributes.iter().find(|a| a.of == of && a.name == name).map(|a| &*a.value)
    }
}

/// An element with all that is in it, but for its text.
#[derive(Clone, Debug, PartialEq)]
pub struct Node<'a, V> {
    /// How it starts.
    pub element: Element<'a, V>,
    /// The elements in it.
    pub children: Vec<Node<'a, V>>,
}

impl<'a, V> std::ops::Deref for Node<'a, V> {
    type Target = Element<'a, V>;

    fn deref(&self) -> &Element<'a, V> {
        &self.element
    }
}

impl<'a, V: Vocabulary> Node<'a, V> {
    /// The first child of that name in the element's own vocabulary.
    pub fn child(&self, name: &str) -> Option<&Node<'a, V>> {
        self.child_in(self.of, name)
    }

    /// The first child of that name in a vocabulary.
    pub fn child_in(&self, of: V, name: &str) -> Option<&Node<'a, V>> {
        self.children.iter().find(|child| child.is(of, name))
    }
}

/// What comes next in a text.
#[derive(Clone, Debug, PartialEq)]
pub enum Event<'a, V> {
    /// An element starts.
    Start(Element<'a, V>),
    /// The last element that started and has not ended ends.
    End,
    /// Text.
    Text(Cow<'a, str>),
}

/// Reads XML.
#[derive(Clone, Debug)]
pub struct Xml<'a, V> {
    text: &'a str,
    at: usize,
    /// The names of the open elements, as they stand there, and how many prefixes were known before each.
    open: Vec<(&'a str, usize)>,
    prefixes: Vec<(&'a str, V)>,
    /// Elements that end before anything else is read.
    ending: usize,
    /// Open elements beyond the deepest.
    over: usize,
    is_broken: bool,
}

/// The character set that the first line of a file says it has, if that is not UTF-8.
fn said_encoding(bytes: &[u8]) -> Option<&'static Encoding> {
    let line = &bytes[..bytes.len().min(200)];
    let line = line.strip_prefix(b"<?xml")?;
    let line = &line[..line.iter().position(|&b| b == b'>')?];
    let after =
        |mark: &[u8]| line.windows(mark.len()).position(|part| part == mark).map(|at| at + mark.len());
    let value = line[after(b"encoding")?..].trim_ascii_start().strip_prefix(b"=")?.trim_ascii_start();
    let (quote, value) = value.split_first().filter(|(quote, _)| matches!(quote, b'"' | b'\''))?;
    let name = &value[..value.iter().position(|b| b == quote)?];
    Encoding::for_label(name)
        .filter(|encoding| encoding.is_ascii_compatible() && *encoding != encoding_rs::UTF_8)
}

/// The text of a part.
pub fn decode(bytes: &[u8]) -> Cow<'_, str> {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units = rest.as_chunks::<2>().0.iter().map(|b| unit(*b));
        Cow::Owned(char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect())
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [b'<', 0, ..] => wide(bytes, u16::from_le_bytes),
        [0, b'<', ..] => wide(bytes, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest),
        _ => match said_encoding(bytes) {
            Some(encoding) => encoding.decode_without_bom_handling(bytes).0,
            None => String::from_utf8_lossy(bytes),
        },
    }
}

impl<'a, V: Vocabulary> Xml<'a, V> {
    /// Reads this text.
    pub fn new(text: &'a str) -> Xml<'a, V> {
        let prefixes = vec![("", V::NONE), ("xml", V::usual("xml"))];
        Xml { text, at: 0, open: Vec::new(), prefixes, ending: 0, over: 0, is_broken: false }
    }

    /// How many elements are open.
    pub fn depth(&self) -> usize {
        self.open.len()
    }

    /// How far it is in the text.
    pub fn place(&self) -> usize {
        self.at
    }

    /// Whether something was no XML until here, or was not all there.
    pub fn is_broken(&self) -> bool {
        self.is_broken
    }

    /// Goes past `end` and gives what is before it.
    fn past(&mut self, inside: &'a str, end: &str) -> &'a str {
        let start = self.text.len() - inside.len();
        match inside.find(end) {
            Some(at) => {
                self.at = start + at + end.len();
                &inside[..at]
            }
            None => {
                self.is_broken = true;
                self.at = self.text.len();
                inside
            }
        }
    }

    fn close(&mut self, name: &str) {
        if self.over > 0 {
            self.over -= 1;
            return;
        }
        // Those that were not closed end with it; one that was never open does nothing.
        match self.open.iter().rev().position(|(open, _)| *open == name) {
            Some(at) => {
                self.is_broken |= at > 0;
                self.ending = at + 1;
            }
            None => self.is_broken = true,
        }
    }

    /// Reads the start of an element; none if there is none to be told of.
    fn start(&mut self, tag: &'a str) -> Option<Element<'a, V>> {
        let start = self.text.len() - tag.len();
        let stops = |c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>' | '<' | '=');
        let name = &tag[..tag.find(stops).unwrap_or(tag.len())];
        if name.is_empty() {
            // A sign that stands for itself.
            self.is_broken = true;
            self.at = start;
            return None;
        }
        let mut at = name.len();
        let mut raw: Vec<(&'a str, &'a str)> = Vec::new();
        let is_empty = loop {
            at += tag[at..].len() - tag[at..].trim_ascii_start().len();
            let rest = &tag[at..];
            if rest.starts_with('>') {
                at += 1;
                break false;
            }
            if rest.starts_with("/>") {
                at += 2;
                break true;
            }
            if rest.is_empty() || rest.starts_with('<') {
                self.is_broken = true;
                break false;
            }
            let word = &rest[..rest.find(stops).unwrap_or(rest.len())];
            let after = rest[word.len()..].trim_ascii_start().strip_prefix('=').map(str::trim_ascii_start);
            let quote = after.and_then(|after| after.chars().next()).filter(|c| matches!(c, '"' | '\''));
            let value = quote.zip(after).and_then(|(quote, after)| after[1..].split_once(quote));
            let Some((value, after)) = value.filter(|_| !word.is_empty()) else {
                self.is_broken = true;
                at += word.len().max(rest.chars().next().map_or(1, char::len_utf8));
                continue;
            };
            raw.push((word, value));
            at = tag.len() - after.len();
        };
        self.at = start + at;
        if self.over > 0 || self.open.len() >= DEEPEST {
            self.is_broken = true;
            self.over += usize::from(!is_empty);
            return None;
        }
        self.open.push((name, self.prefixes.len()));
        self.ending = usize::from(is_empty);
        for (word, value) in &raw {
            let prefix = if *word == "xmlns" { Some("") } else { word.strip_prefix("xmlns:") };
            if let Some(prefix) = prefix {
                if self.prefixes.len() < MOST_PREFIXES {
                    self.prefixes.push((prefix, V::of(value.trim())));
                } else {
                    self.is_broken = true;
                }
            }
        }
        let (of, name) = self.resolve(name);
        let mut attributes = Vec::with_capacity(raw.len());
        for (word, value) in raw {
            if word == "xmlns" || word.starts_with("xmlns:") {
                continue;
            }
            let (of, name) = if word.contains(':') { self.resolve(word) } else { (V::NONE, word) };
            attributes.push(Attribute { of, name, value: self.unescape(value) });
        }
        Some(Element { of, name, attributes })
    }

    fn resolve(&self, name: &'a str) -> (V, &'a str) {
        let (prefix, name) = name.split_once(':').unwrap_or(("", name));
        let known = self.prefixes.iter().rev().find(|(known, _)| *known == prefix);
        (known.map_or_else(|| V::usual(prefix), |(_, of)| *of), name)
    }

    fn unescape(&mut self, text: &'a str) -> Cow<'a, str> {
        if !text.contains('&') {
            return Cow::Borrowed(text);
        }
        let mut out = String::with_capacity(text.len());
        let mut parts = text.split('&');
        out.push_str(parts.next().unwrap_or_default());
        for part in parts {
            let (name, rest) = part.split_once(';').unwrap_or((part, ""));
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => name.strip_prefix('#').and_then(|n| {
                    let hex = n.strip_prefix(['x', 'X']);
                    let n = hex.map_or_else(|| n.parse(), |hex| u32::from_str_radix(hex, 16));
                    char::from_u32(n.ok()?)
                }),
            };
            match c {
                Some(c) => {
                    out.push(c);
                    out.push_str(rest);
                }
                None => {
                    self.is_broken = true;
                    out.push('&');
                    out.push_str(part);
                }
            }
        }
        Cow::Owned(out)
    }

    /// Goes past the end of the element that has just started.
    pub fn skip(&mut self) {
        let depth = self.depth();
        while self.depth() >= depth && self.next().is_some() {}
    }

    /// All text in the element that has just started, that of elements in it too; its end is read as well.
    pub fn text(&mut self) -> String {
        let depth = self.depth();
        let mut out = String::new();
        while self.depth() >= depth
            && let Some(event) = self.next()
        {
            if let Event::Text(text) = event {
                out.push_str(&text);
            }
        }
        out
    }

    /// The element that has just started as a whole; its end is read too.
    pub fn node(&mut self, element: Element<'a, V>) -> Node<'a, V> {
        let mut count = 0;
        self.child(element, 0, &mut count)
    }

    fn child(&mut self, element: Element<'a, V>, depth: usize, count: &mut usize) -> Node<'a, V> {
        let mut node = Node { element, children: Vec::new() };
        *count += 1;
        if depth == DEEPEST_NODE {
            self.is_broken = true;
            self.skip();
            return node;
        }
        while let Some(event) = self.next() {
            match event {
                Event::End => break,
                Event::Start(_) if *count >= MOST_NODES => {
                    self.is_broken = true;
                    self.skip();
                }
                Event::Start(element) => {
                    let child = self.child(element, depth + 1, count);
                    node.children.push(child);
                }
                Event::Text(_) => {}
            }
        }
        node
    }
}

/// The next tag or stretch of text. An element that is empty ends right after it starts, and at the end of a part that was cut
/// off all that is open does.
impl<'a, V: Vocabulary> Iterator for Xml<'a, V> {
    type Item = Event<'a, V>;

    fn next(&mut self) -> Option<Event<'a, V>> {
        loop {
            if self.ending > 0 {
                self.ending -= 1;
                let (_, prefixes) = self.open.pop()?;
                self.prefixes.truncate(prefixes);
                return Some(Event::End);
            }
            let rest = &self.text[self.at..];
            if rest.is_empty() {
                if self.open.is_empty() {
                    return None;
                }
                self.is_broken = true;
                self.ending = self.open.len();
                continue;
            }
            let Some(tag) = rest.strip_prefix('<') else {
                let end = rest.find('<').unwrap_or(rest.len());
                self.at += end;
                if self.over > 0 {
                    continue;
                }
                return Some(Event::Text(self.unescape(&rest[..end])));
            };
            if let Some(inside) = tag.strip_prefix("![CDATA[") {
                let text = self.past(inside, "]]>");
                if self.over == 0 {
                    return Some(Event::Text(Cow::Borrowed(text)));
                }
            } else if let Some(inside) = tag.strip_prefix("!--") {
                self.past(inside, "-->");
            } else if let Some(inside) = tag.strip_prefix('?') {
                self.past(inside, "?>");
            } else if let Some(inside) = tag.strip_prefix('!') {
                // What kind of file it is, as old files say it. One with definitions of its own is not read so.
                let has_own = inside.find(['[', '>']).is_some_and(|at| inside[at..].starts_with('['));
                self.is_broken |= has_own || !inside.starts_with("DOCTYPE");
                self.past(inside, if has_own { "]>" } else { ">" });
            } else if let Some(inside) = tag.strip_prefix('/') {
                let name = self.past(inside, ">").trim_end();
                self.close(name);
            } else if let Some(element) = self.start(tag) {
                return Some(Event::Start(element));
            }
        }
    }
}

/// Text for XML: without the control characters it cannot have, and with the signs that mean something in it as words.
pub fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // As they are they would be read as spaces.
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\0'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Of {
        None,
        W,
        Other,
    }

    impl Vocabulary for Of {
        const NONE: Of = Of::None;

        fn of(address: &str) -> Of {
            match address {
                "" => Of::None,
                "w" | "w-strict" => Of::W,
                _ => Of::Other,
            }
        }

        fn usual(prefix: &str) -> Of {
            if prefix == "w" { Of::W } else { Of::Other }
        }
    }

    /// What is read, in a line.
    fn events(text: &str) -> (String, bool) {
        let mut xml = Xml::<Of>::new(text);
        let mut out = String::new();
        for event in &mut xml {
            match event {
                Event::Start(e) => {
                    out.push_str(&format!("<{:?}:{}", e.of, e.name));
                    for a in &e.attributes {
                        out.push_str(&format!(" {:?}:{}={}", a.of, a.name, a.value));
                    }
                    out.push('>');
                }
                Event::End => out.push_str("</>"),
                Event::Text(text) => out.push_str(&text),
            }
        }
        (out, xml.is_broken())
    }

    #[test]
    fn tags_and_text() {
        let xml = "<?xml version=\"1.0\"?><!DOCTYPE p PUBLIC \"-//a//b\" \"p.dtd\"><!-- a > b --><w:p xmlns:w=\"w\">\
                   <w:t w:val='a \"b\"' x=\"&lt;1\">A &amp; B&#8364;&#x20AC;<![CDATA[<c>]]></w:t ><w:tab/></w:p>";
        let read = "<W:p><W:t W:val=a \"b\" None:x=<1>A & B€€<c></><W:tab></></>";
        assert_eq!(events(xml), (read.to_owned(), false));
    }

    /// Prefixes are the file's own, and hold as far as the element that says them.
    #[test]
    fn vocabularies() {
        let read = events("<ns0:p xmlns:ns0='w-strict'><t xmlns='w'><b/></t><t/><m:x/></ns0:p><w:p/>").0;
        assert_eq!(read, "<W:p><W:t><W:b></></><None:t></><Other:x></></><W:p></>");
        // Of more names than anybody uses the rest is left alone.
        let many: String = (0..10_000).map(|n| format!(" xmlns:a{n}='w'")).collect();
        let (read, is_broken) = events(&format!("<p{many}><a5:b/><a9000:b/></p>"));
        assert_eq!((&read[..], is_broken), ("<None:p><W:b></><Other:b></></>", true));
    }

    #[test]
    fn broken_files() {
        let read = |text: &str| events(text);
        assert_eq!(read("<a><b>text"), ("<None:a><None:b>text</></>".into(), true));
        assert_eq!(read("<a><b>t</a>u"), ("<None:a><None:b>t</></>u".into(), true));
        assert_eq!(read("<a></b>t</a>"), ("<None:a>t</>".into(), true));
        assert_eq!(read("<a b c='1' d=2 e='3>"), ("<None:a None:c=1></>".into(), true));
        assert_eq!(read("a < b &foo; &#xffffffff; &"), ("a  b &foo; &#xffffffff; &".into(), true));
        assert_eq!(read("<!DOCTYPE a [<!ENTITY b 'c'>]><a/>"), ("<None:a></>".into(), true));
        for text in
            ["<", "</", "<a", "<a ", "<a b", "<a b=", "<a b='", "<!", "<!--", "<![CDATA[", "<?", "&#;"]
        {
            read(text);
        }
        // More than anybody nests.
        let deep = "<a>".repeat(100_000) + "x" + &"</a>".repeat(100_000);
        let (read, is_broken) = events(&deep);
        assert!(is_broken && read.matches("</>").count() == DEEPEST);
    }

    #[test]
    fn nodes() {
        let mut xml = Xml::<Of>::new("<a><b c='1'><d/></b>text<e/></a><f>1<g>2</g></f><h/>");
        let Some(Event::Start(a)) = xml.next() else { panic!() };
        let node = xml.node(a);
        assert_eq!(node.children.len(), 2);
        assert_eq!(node.child("b").unwrap().get("c"), Some("1"));
        assert!(matches!(xml.next(), Some(Event::Start(f)) if f.name == "f"));
        assert_eq!(xml.text(), "12");
        assert!(matches!(xml.next(), Some(Event::Start(h)) if h.name == "h"));
        assert!(matches!(xml.next(), Some(Event::End)) && xml.next().is_none());
        let deep = "<a>".repeat(400);
        let mut xml = Xml::<Of>::new(&deep);
        let Some(Event::Start(a)) = xml.next() else { panic!() };
        xml.node(a);
        assert!(xml.next().is_none() && xml.is_broken());
    }

    #[test]
    fn texts() {
        assert_eq!(decode(b"\xef\xbb\xbf<a>"), "<a>");
        assert_eq!(decode(b"\xff\xfe<\0a\0"), "<a");
        assert_eq!(decode(b"\0<\0a"), "<a");
        assert_eq!(
            decode(b"<?xml version='1.0' encoding = 'ISO-8859-2'?><a>\xb3")
                .strip_suffix('\u{142}')
                .map(str::len),
            Some(48)
        );
        for other in ["encoding=\"UTF-8\"?>", "encoding=\"?>", "encoding=\"no-such-set\"?>", "?>", ""] {
            let file = [b"<?xml version=\"1.0\" ", other.as_bytes(), b"\xc3\xa9"].concat();
            assert!(decode(&file).ends_with('é'), "{other}");
        }
        let mut out = String::new();
        escape("a<b> & \"c\"\u{1}\t", &mut out);
        assert_eq!(out, "a&lt;b&gt; &amp; &quot;c&quot;&#9;");
    }
}
