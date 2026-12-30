//! The format of OpenOffice 1 and StarOffice 6 and 7 (.sxw), from which OpenDocument was made. A part of such a file is turned into one of
//! OpenDocument here, so that there is one reader for both: most names are the same, and what follows is what is not.

use docmeleon_core::{Budget, Error};
use docmeleon_packing::xml::{Attribute, Element, Event, Node, Xml, escape};

use crate::names::{ADDRESSES, Of};

/// A part in OpenDocument, and whether something in it was no XML.
pub(crate) fn newer(part: &str, budget: &mut Budget) -> Result<(String, bool), Error> {
    budget.work(part.len())?;
    let mut xml = Xml::<Of>::new(part);
    let mut newer = Newer { out: String::new(), open: Vec::new() };
    let mut paid = 0;
    while let Some(event) = xml.next() {
        match event {
            Event::Start(element) if element.is(Of::Style, "properties") => {
                let around = newer.open.last().map_or(&[][..], |open| open.looks);
                let start = xml.place();
                let node = xml.node(element);
                budget.memory((xml.place() - start).saturating_mul(20))?;
                newer.looks(&node, around);
            }
            Event::Start(element) => newer.start(element),
            Event::Text(text) => escape(&text, &mut newer.out),
            Event::End => newer.end(),
        }
        budget.memory(newer.out.len() - paid)?;
        paid = newer.out.len();
    }
    while !newer.open.is_empty() {
        newer.end();
    }
    Ok((newer.out, xml.is_broken()))
}

/// An element that has not ended.
struct Open<'a> {
    /// What it is called now, or nothing if only what is in it is there.
    name: Option<(Of, &'a str)>,
    /// One that was put around it.
    around: Option<(Of, &'static str)>,
    /// What the properties in it are called now.
    looks: &'static [&'static str],
}

struct Newer<'a> {
    out: String,
    open: Vec<Open<'a>>,
}

/// The families of styles, their names now, and which properties they have.
const FAMILIES: [(&str, &str, &[&str]); 8] = [
    ("paragraph", "paragraph", &["paragraph-properties", "text-properties"]),
    ("text", "text", &["text-properties"]),
    ("section", "section", &["section-properties"]),
    ("table", "table", &["table-properties"]),
    ("table-column", "table-column", &["table-column-properties"]),
    ("table-row", "table-row", &["table-row-properties"]),
    ("table-cell", "table-cell", &["table-cell-properties"]),
    ("graphics", "graphic", &["graphic-properties"]),
];

/// Elements with other names now.
const ELEMENTS: [(Of, &str, &str); 17] = [
    (Of::Office, "font-decls", "font-face-decls"),
    (Of::Style, "font-decl", "font-face"),
    (Of::Style, "page-master", "page-layout"),
    (Of::Text, "ordered-list", "list"),
    (Of::Text, "unordered-list", "list"),
    (Of::Text, "tab-stop", "tab"),
    (Of::Text, "footnote", "note"),
    (Of::Text, "endnote", "note"),
    (Of::Text, "footnote-citation", "note-citation"),
    (Of::Text, "endnote-citation", "note-citation"),
    (Of::Text, "footnote-body", "note-body"),
    (Of::Text, "endnote-body", "note-body"),
    (Of::Text, "footnote-ref", "note-ref"),
    (Of::Text, "endnote-ref", "note-ref"),
    (Of::Text, "footnotes-configuration", "notes-configuration"),
    (Of::Text, "endnotes-configuration", "notes-configuration"),
    (Of::Table, "sub-table", "table"),
];

/// Attributes with other names now: whose they are, and their old and new names.
const ATTRIBUTES: [(&str, &str, Of, &str); 5] = [
    ("master-page", "page-master-name", Of::Style, "page-layout-name"),
    ("h", "level", Of::Text, "outline-level"),
    ("column", "margin-left", Of::Fo, "start-indent"),
    ("column", "margin-right", Of::Fo, "end-indent"),
    ("tab-stop", "leader-char", Of::Style, "leader-text"),
];

/// The program could not part the rows of a table over two pages. Later ones that write this format say it if they do.
const WHOLE_ROWS: &str = "<style:default-style style:family=\"table-row\"><style:table-row-properties fo:keep-together=\"always\"/></style:default-style>";

/// The kinds of lines below text, with their style, how many they are and how thick.
const UNDERLINES: [(&str, [&str; 3]); 18] = [
    ("none", ["none", "none", "auto"]),
    ("single", ["solid", "single", "auto"]),
    ("double", ["solid", "double", "auto"]),
    ("dotted", ["dotted", "single", "auto"]),
    ("dash", ["dash", "single", "auto"]),
    ("long-dash", ["long-dash", "single", "auto"]),
    ("dot-dash", ["dot-dash", "single", "auto"]),
    ("dot-dot-dash", ["dot-dot-dash", "single", "auto"]),
    ("wave", ["wave", "single", "auto"]),
    ("bold", ["solid", "single", "bold"]),
    ("bold-dotted", ["dotted", "single", "bold"]),
    ("bold-dash", ["dash", "single", "bold"]),
    ("bold-long-dash", ["long-dash", "single", "bold"]),
    ("bold-dot-dash", ["dot-dash", "single", "bold"]),
    ("bold-dot-dot-dash", ["dot-dot-dash", "single", "bold"]),
    ("bold-wave", ["wave", "single", "bold"]),
    ("double-wave", ["wave", "double", "auto"]),
    ("small-wave", ["wave", "single", "auto"]),
];

impl<'a> Newer<'a> {
    fn name(&mut self, of: Of, name: &str) {
        let prefix = match of {
            Of::Plain => "",
            Of::Xml => "xml",
            _ => ADDRESSES.iter().find(|(known, ..)| *known == of).map_or("other", |(_, prefix, _)| *prefix),
        };
        self.out.push_str(prefix);
        if of != Of::Plain {
            self.out.push(':');
        }
        self.out.push_str(name);
    }

    fn tag(&mut self, of: Of, name: &str) {
        self.out.push('<');
        self.name(of, name);
    }

    fn say(&mut self, of: Of, name: &str, value: &str) {
        self.out.push(' ');
        self.name(of, name);
        self.out.push_str("=\"");
        escape(value, &mut self.out);
        self.out.push('"');
    }

    /// The attributes of an element, but for one, and for addresses.
    fn say_all(&mut self, element: &Element<Of>, but: &str) {
        for said in &element.attributes {
            // Names of others can be the same once their prefix is gone.
            if said.name == but || matches!(said.of, Of::Other | Of::Xlink) {
                continue;
            }
            let is_it = |(of, old, ..): &&(&str, &str, Of, &str)| (*of, *old) == (element.name, said.name);
            match ATTRIBUTES.iter().find(is_it) {
                Some((.., of, new)) => self.say(*of, new, &said.value),
                None => self.say(said.of, said.name, &said.value),
            }
        }
    }

    /// Where something is that an element names. What is in the same file began with a sign there that now only a place in the text has.
    fn address(&mut self, element: &Element<Of>) {
        if let Some(address) = element.get_in(Of::Xlink, "href") {
            let is_place = element.is(Of::Text, "a");
            let within = address.strip_prefix('#').filter(|_| !is_place);
            self.say(Of::Xlink, "href", within.unwrap_or(address));
        }
    }

    fn end(&mut self) {
        let Some(open) = self.open.pop() else { return };
        for (of, name) in [open.name, open.around].into_iter().flatten() {
            self.out.push_str("</");
            self.name(of, name);
            self.out.push('>');
        }
    }

    fn start(&mut self, element: Element<'a, Of>) {
        let Element { of, name, .. } = element;
        let mut open = Open { name: Some((of, name)), around: None, looks: &[] };
        match (of, name) {
            (Of::Meta, "keywords") => {
                open.name = None;
                self.open.push(open);
                return;
            }
            (Of::Office, "body") => {
                self.out.push_str("<office:body>");
                open.name = Some((Of::Office, "text"));
                open.around = Some((Of::Office, "body"));
                self.tag(Of::Office, "text");
            }
            (
                Of::Draw,
                "image" | "text-box" | "object" | "object-ole" | "applet" | "plugin" | "floating-frame",
            ) => {
                self.framed(&element);
                return;
            }
            // In a picture: see there.
            (Of::Office, "binary-data")
                if self.open.last().is_some_and(|open| open.name == Some((Of::Draw, "frame"))) =>
            {
                self.out.push_str("<draw:image>");
                open.around = Some((Of::Draw, "image"));
                self.tag(of, name);
            }
            _ => {
                let known = ELEMENTS.iter().find(|known| (known.0, known.1) == (of, name));
                let new = known.map_or(name, |(.., new)| *new);
                open.name = Some((of, new));
                self.tag(of, new);
                if let Some(class) = ["footnote", "endnote"].into_iter().find(|class| name.starts_with(class))
                {
                    self.say(Of::Text, "note-class", class);
                }
                let mut but = "";
                match (of, name) {
                    (Of::Style, "style" | "default-style") => {
                        but = "family";
                        let family = element.get(but).unwrap_or_default();
                        let known = FAMILIES.iter().find(|(old, ..)| *old == family);
                        open.looks = known.map_or(&[], |(.., looks)| *looks);
                        self.say(Of::Style, but, known.map_or(family, |(_, new, _)| *new));
                        // Which style headings have was the same for all files, and is said by no other word.
                        let level = element.get("name").and_then(|name| name.strip_prefix("Heading "));
                        let is_level =
                            |level: &&str| level.parse().is_ok_and(|level| (1..=10).contains(&level));
                        if let Some(level) = level.filter(is_level).filter(|_| family == "paragraph") {
                            self.say(Of::Style, "default-outline-level", level);
                        }
                    }
                    (Of::Style, "page-master") => open.looks = &["page-layout-properties"],
                    (Of::Style, "header-style" | "footer-style") => {
                        open.looks = &["header-footer-properties"];
                    }
                    (Of::Text, name) if name.contains("-level-style") => {
                        open.looks = &["list-level-properties", "text-properties"];
                    }
                    (Of::Style, "font-decl") => {
                        if let Some(family) = element.get_in(Of::Fo, "font-family") {
                            self.say(Of::Svg, "font-family", family);
                        }
                    }
                    _ => {}
                }
                self.say_all(&element, but);
                self.address(&element);
                if element.is(Of::Text, "a") && element.get("style-name").is_none() {
                    // It looks so without a word.
                    self.say(Of::Text, "style-name", "Internet link");
                }
            }
        }
        self.out.push('>');
        self.open.push(open);
        if element.is(Of::Office, "styles") {
            self.out.push_str(WHOLE_ROWS);
        }
    }

    /// Pictures, texts beside the text and objects had no frame around them.
    fn framed(&mut self, element: &Element<'a, Of>) {
        self.tag(Of::Draw, "frame");
        self.say_all(element, "");
        self.out.push('>');
        self.tag(Of::Draw, element.name);
        self.address(element);
        let mut open = Open { name: Some((Of::Draw, element.name)), around: None, looks: &[] };
        if element.name == "image" {
            // What was in it now is in the frame: the words that say what it shows.
            self.out.push_str("/>");
            open.name = Some((Of::Draw, "frame"));
        } else {
            open.around = Some((Of::Draw, "frame"));
            self.out.push('>');
        }
        self.open.push(open);
    }

    /// Properties of all kinds were in one element. Each of those that have a part of them now gets them all, but for what would mean
    /// something else there.
    fn looks(&mut self, node: &Node<'a, Of>, names: &[&'static str]) {
        for &name in names {
            self.tag(Of::Style, name);
            let is_text = name == "text-properties";
            for said in &node.attributes {
                self.look(said, is_text);
            }
            self.out.push('>');
            for child in node.children.iter().filter(|_| !is_text) {
                self.node(child);
            }
            self.out.push_str("</");
            self.name(Of::Style, name);
            self.out.push('>');
        }
    }

    fn look(&mut self, said: &Attribute<'a, Of>, is_text: bool) {
        let value = &*said.value;
        let is_yes = value.trim() == "true";
        match (said.of, said.name) {
            (Of::Other, _) => {}
            (Of::Fo, "background-color") if is_text => {}
            (Of::Style, "text-background-color") => {
                if is_text {
                    self.say(Of::Fo, "background-color", value);
                }
            }
            (Of::Style, "text-underline") => {
                if let Some((_, parts)) = UNDERLINES.iter().find(|(known, _)| *known == value.trim()) {
                    for (name, part) in ["style", "type", "width"].iter().zip(parts) {
                        self.say(Of::Style, &format!("text-underline-{name}"), part);
                    }
                }
            }
            (Of::Style, "text-crossing-out") => {
                let kind = match value.trim() {
                    "none" => "none",
                    "double-line" => "double",
                    _ => "single",
                };
                self.say(Of::Style, "text-line-through-type", kind);
            }
            (Of::Fo, "score-spaces") => {
                let mode = if is_yes { "continuous" } else { "skip-white-space" };
                self.say(Of::Style, "text-underline-mode", mode);
            }
            (_, "keep-with-next") => {
                self.say(Of::Fo, "keep-with-next", if is_yes { "always" } else { "auto" });
            }
            (Of::Style, "break-inside") => {
                self.say(Of::Fo, "keep-together", if value.trim() == "avoid" { "always" } else { "auto" });
            }
            (Of::Fo, "vertical-align") => self.say(Of::Style, "vertical-align", value),
            // No page has this number: it goes on.
            (Of::Style, "page-number") if value.trim() == "0" => self.say(Of::Style, "page-number", "auto"),
            _ => self.say(said.of, said.name, value),
        }
    }

    /// What is in properties: tab stops, columns, a picture behind something.
    fn node(&mut self, node: &Node<'a, Of>) {
        self.tag(node.of, node.name);
        self.say_all(node, "");
        self.address(node);
        self.out.push('>');
        for child in &node.children {
            self.node(child);
        }
        self.out.push_str("</");
        self.name(node.of, node.name);
        self.out.push('>');
    }
}
