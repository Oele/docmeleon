//! The elements of a part, without those that hold one thing in several forms: of these only the first form that is known here is
//! read (ECMA-376 part 3, 10).

use crate::names::{Element, Event, Node, Of, Xml};

/// What a program must know for a form that this reader takes: drawings with shapes, groups and canvases, and Word's own
/// additions, which are left out where they are not known.
const KNOWN: &[&str] =
    &["wps", "wpg", "wpc", "w14", "w15", "w16", "w16cid", "w16se", "wp14", "a14", "wne", "v", "o"];

/// An element that is not told of.
#[derive(Clone, Debug)]
struct Hidden {
    /// How many elements are open when it ends.
    depth: usize,
    /// Of the one with the forms: whether one of them has been taken.
    is_taken: Option<bool>,
}

/// Reads a part.
#[derive(Clone, Debug)]
pub(super) struct Events<'a> {
    xml: Xml<'a>,
    hidden: Vec<Hidden>,
}

impl<'a> Events<'a> {
    pub(super) fn new(text: &'a str) -> Events<'a> {
        Events { xml: Xml::new(text), hidden: Vec::new() }
    }

    pub(super) fn next(&mut self) -> Option<Event<'a>> {
        loop {
            let event = self.xml.next()?;
            match &event {
                Event::Start(e) if e.of == Of::Compatibility => {
                    let around = self.hidden.last_mut().and_then(|around| around.is_taken.as_mut());
                    let is_form = e.name != "AlternateContent";
                    let is_wanted = match (is_form, around) {
                        (false, _) => true,
                        (true, Some(true)) => false,
                        (true, _) if e.name == "Choice" => {
                            let needs = e.get_in(Of::None, "Requires").unwrap_or_default();
                            needs.split_whitespace().all(|name| KNOWN.contains(&name))
                        }
                        (true, _) => true,
                    };
                    if !is_wanted {
                        Xml::skip(&mut self.xml);
                        continue;
                    }
                    if is_form && let Some(around) = self.hidden.last_mut() {
                        around.is_taken = around.is_taken.map(|_| true);
                    }
                    let depth = self.xml.depth() - 1;
                    self.hidden.push(Hidden { depth, is_taken: (!is_form).then_some(false) });
                }
                Event::End if self.hidden.last().is_some_and(|hidden| hidden.depth == self.xml.depth()) => {
                    self.hidden.pop();
                }
                _ => return Some(event),
            }
        }
    }

    pub(super) fn depth(&self) -> usize {
        self.xml.depth()
    }

    pub(super) fn place(&self) -> usize {
        self.xml.place()
    }

    pub(super) fn is_broken(&self) -> bool {
        self.xml.is_broken()
    }

    pub(super) fn skip(&mut self) {
        Xml::skip(&mut self.xml);
    }

    pub(super) fn text(&mut self) -> String {
        self.xml.text()
    }

    pub(super) fn node(&mut self, element: Element<'a>) -> Node<'a> {
        self.xml.node(element)
    }

    /// Goes through what is in the element that has just started, up to its end. `take` gets the elements of Word's own; what is in one that it does
    /// not read to its end comes as if it stood there itself.
    pub(super) fn each(&mut self, mut take: impl FnMut(&mut Events<'a>, Element<'a>)) {
        let depth = self.depth();
        while self.depth() >= depth
            && let Some(event) = self.next()
        {
            if let Event::Start(e) = event
                && e.of == Of::Word
            {
                take(self, e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_form_of_each() {
        let of = |inside: &str| {
            let mut events = Events::new(inside);
            let mut out = String::new();
            while let Some(event) = events.next() {
                match event {
                    Event::Start(e) => out.push_str(e.name),
                    Event::End => out.push('.'),
                    Event::Text(_) => {}
                }
            }
            out
        };
        let forms = |one: &str| {
            format!(
                "<a><mc:AlternateContent><mc:Choice Requires='{one}'><b/></mc:Choice><mc:Choice Requires='w14'><c/></mc:Choice><mc:Fallback><d/></mc:Fallback></mc:AlternateContent><e/></a>"
            )
        };
        assert_eq!(of(&forms("wps wpg")), "ab.e..");
        assert_eq!(of(&forms("cx1")), "ac.e..");
        assert_eq!(
            of(
                "<mc:AlternateContent><mc:Choice Requires='x'><b/></mc:Choice><mc:Fallback><mc:AlternateContent><mc:Choice Requires='v'><c/></mc:Choice></mc:AlternateContent><d/></mc:Fallback></mc:AlternateContent>"
            ),
            "c.d."
        );
    }
}
