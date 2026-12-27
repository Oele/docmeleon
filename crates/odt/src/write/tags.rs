//! XML while it is made.

use docmeleon_core::Length;
use docmeleon_packing::xml::escape;

use crate::units::write_length;

/// Tags and text, each after the other.
#[derive(Default)]
pub(super) struct Tags {
    text: String,
    /// The elements that have not ended.
    open: Vec<&'static str>,
    /// The last one can still get attributes.
    is_starting: bool,
}

impl Tags {
    fn go_on(&mut self) {
        if std::mem::replace(&mut self.is_starting, false) {
            self.text.push('>');
        }
    }

    /// An element starts.
    pub(super) fn start(&mut self, name: &'static str) -> &mut Tags {
        self.go_on();
        self.text.push('<');
        self.text.push_str(name);
        self.open.push(name);
        self.is_starting = true;
        self
    }

    /// An attribute of the element that has just started.
    pub(super) fn say(&mut self, name: &str, value: &str) -> &mut Tags {
        self.say_with(name, |out| escape(value, out))
    }

    pub(super) fn say_length(&mut self, name: &str, value: Length) -> &mut Tags {
        self.say_with(name, |out| write_length(value, out))
    }

    fn say_with(&mut self, name: &str, value: impl FnOnce(&mut String)) -> &mut Tags {
        self.text.push(' ');
        self.text.push_str(name);
        self.text.push_str("=\"");
        value(&mut self.text);
        self.text.push('"');
        self
    }

    /// The last element that has started ends.
    pub(super) fn end(&mut self) -> &mut Tags {
        let name = self.open.pop().unwrap_or_default();
        if std::mem::replace(&mut self.is_starting, false) {
            self.text.push_str("/>");
        } else {
            self.text.push_str("</");
            self.text.push_str(name);
            self.text.push('>');
        }
        self
    }

    /// Text in the element that is open.
    pub(super) fn text(&mut self, text: &str) -> &mut Tags {
        self.go_on();
        escape(text, &mut self.text);
        self
    }

    /// Something that is XML already.
    pub(super) fn raw(&mut self, xml: &str) -> &mut Tags {
        self.go_on();
        self.text.push_str(xml);
        self
    }

    /// A line end that a reader leaves out.
    pub(super) fn line(&mut self) -> &mut Tags {
        self.go_on();
        self.text.push('\n');
        self
    }

    /// Puts an attribute before the others of the first element.
    pub(super) fn say_first(&mut self, name: &str, value: &str) {
        let at = self.text.find([' ', '>', '/']).unwrap_or(self.text.len());
        let mut said = format!(" {name}=\"");
        escape(value, &mut said);
        said.push('"');
        self.text.insert_str(at, &said);
    }

    /// Puts something else where `old` stands.
    pub(super) fn replace(&mut self, at: usize, old: &str, new: &str) {
        if self.text.get(at..).is_some_and(|rest| rest.starts_with(old)) {
            self.text.replace_range(at..at + old.len(), new);
        }
    }

    pub(super) fn len(&self) -> usize {
        self.text.len()
    }

    /// Forgets an element that has just started here, and says nothing.
    pub(super) fn take_back(&mut self, start: usize) {
        self.text.truncate(start);
        self.open.pop();
        // The one around it may have had only attributes.
        self.is_starting = self.text.ends_with('"');
    }

    /// All of it. What was open ends.
    pub(super) fn finish(mut self) -> String {
        while !self.open.is_empty() {
            self.end();
        }
        self.text
    }
}
