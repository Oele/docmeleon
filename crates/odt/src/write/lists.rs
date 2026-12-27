//! Lists: their levels as styles, and their items as elements in each other.

use docmeleon_core::{Error, How, Place, What};
use docmeleon_text::{
    Alignment, CharProps, Item, LabelEnd, LabelPart, Level, List, ListId, NumberKind, StyleId, StyleKind,
};

use super::Writer;
use super::props::{USUAL_SIZE, chars, raise};
use super::sheet::is_letter;
use super::story::Flow;
use super::tags::Tags;
use crate::read::number_name;

/// What stands before an item, as the attributes of a level say it.
#[derive(Debug, Default, PartialEq, Eq)]
struct Shape {
    before: String,
    /// How many levels show their numbers.
    shown: usize,
    behind: String,
    /// All of it in LibreOffice's way, where the standard has none.
    format: Option<String>,
}

/// The attributes for the label of a level, counted from 0. The levels of which the number is shown must have one.
fn shape(level: &Level, at: usize, has_number: impl Fn(usize) -> bool) -> Shape {
    let is_number = |part: &LabelPart| matches!(part, LabelPart::Number(_));
    let as_text = |parts: &[LabelPart]| -> String {
        parts.iter().map(|part| if let LabelPart::Text(text) = part { &text[..] } else { "" }).collect()
    };
    let label = &level.label;
    let Some(first) = label.iter().position(is_number) else {
        return Shape { before: as_text(label), ..Shape::default() };
    };
    let last = label.iter().rposition(is_number).unwrap_or(first);
    let LabelPart::Number(from) = label[first] else { return Shape::default() };
    let shown = (at + 1).saturating_sub(usize::from(from)).max(1);
    let mut shape =
        Shape { before: as_text(&label[..first]), shown, behind: as_text(&label[last + 1..]), format: None };
    // What the standard makes of it.
    let mut usual = Vec::new();
    for k in (usize::from(from)..=at).filter(|k| *k == at || has_number(*k)) {
        if !usual.is_empty() {
            usual.push(LabelPart::Text(".".to_owned()));
        }
        usual.push(LabelPart::Number(k as u8));
    }
    if usual != label[first..=last] {
        let part = |part: &LabelPart| match part {
            LabelPart::Text(text) => text.clone(),
            LabelPart::Number(k) => format!("%{}%", u32::from(*k) + 1),
        };
        shape.format = Some(label.iter().map(part).collect());
    }
    shape
}

impl Writer<'_> {
    /// The styles of the lists, and those for characters that their labels need. They get their names here.
    pub(super) fn lists(&mut self) -> Result<String, Error> {
        let document = self.document;
        self.list_names = (1..=document.lists.len()).map(|n| format!("List_{n}")).collect();
        let (mut looks, mut out) = (Tags::default(), Tags::default());
        let mut made: Vec<(CharProps, String)> = Vec::new();
        for (i, list) in document.lists.iter().enumerate() {
            let id = ListId(i as u32);
            self.budget.memory(size_of::<List>() + list.levels.len() * 1000)?;
            for (at, level) in list.levels.iter().enumerate().take(List::MOST_LEVELS) {
                self.budget.work(document.styles.len() + made.len())?;
                if level.chars.is_empty() {
                    continue;
                }
                let known = document.styles.iter().position(|style| {
                    style.kind == StyleKind::Character
                        && style.chars == level.chars
                        && style.based_on.is_none()
                });
                let made_one =
                    made.iter().find(|(look, _)| *look == level.chars).map(|(_, name)| name.clone());
                let name = match known.map(|at| self.names[at].clone()).or(made_one) {
                    Some(name) => name,
                    None => {
                        let name = self.new_name(&format!("Label_{}_", made.len()));
                        looks.start("style:style").say("style:name", &name);
                        looks
                            .say("style:display-name", &format!("Label {}", made.len() + 1))
                            .say("style:family", "text");
                        self.label_look(level, &mut looks);
                        looks.end().line();
                        made.push((level.chars.clone(), name.clone()));
                        name
                    }
                };
                self.list_looks.insert((id, at), name);
            }
            self.list(id, list, &mut out);
        }
        looks.raw(&out.finish());
        Ok(looks.finish())
    }

    fn label_look(&mut self, level: &Level, out: &mut Tags) {
        let look = &level.chars;
        self.tell_fonts(look);
        let size = look.size.or(self.plain_chars.size).unwrap_or(USUAL_SIZE);
        chars(out, look, raise(look.position.unwrap_or_default(), size), None);
    }

    fn list(&mut self, id: ListId, list: &List, out: &mut Tags) {
        if !list.own.iter().all(|own| own.format == "odt") {
            self.losses.add(What::Own, How::Dropped, Place::Document);
        }
        out.start("text:list-style").say("style:name", &self.list_names[id.0 as usize]).line();
        for (at, level) in list.levels.iter().enumerate().take(List::MOST_LEVELS) {
            let look = self.list_looks.get(&(id, at)).cloned();
            let has_number = |k: usize| list.levels.get(k).is_some_and(|level| level_name(level) != Some(""));
            let shape = shape(level, at, has_number);
            let number = (at + 1).to_string();
            let mut is_sign = shape.before.chars();
            // One of which another level shows the number has to say where these begin.
            let is_counted =
                list.levels.iter().any(|level| level.label.contains(&LabelPart::Number(at as u8)));
            if shape.shown == 0
                && (level.start == 1 || !is_counted)
                && let (Some(sign), None) = (is_sign.next(), is_sign.next())
            {
                out.start("text:list-level-style-bullet").say("text:level", &number);
                if let Some(look) = &look {
                    out.say("text:style-name", look);
                }
                out.say("text:bullet-char", sign.encode_utf8(&mut [0; 4]));
            } else {
                self.number_level(list, at, &shape, look.as_deref(), out);
            }
            self.level_place(level, out);
            if !level.chars.is_empty() {
                // LibreOffice takes the font of a sign from here, and all else from the style.
                self.label_look(level, out);
            }
            out.end().line();
        }
        out.end().line();
    }

    fn number_level(&mut self, list: &List, at: usize, shape: &Shape, look: Option<&str>, out: &mut Tags) {
        let level = &list.levels[at];
        out.start("text:list-level-style-number").say("text:level", &(at + 1).to_string());
        if let Some(look) = look {
            out.say("text:style-name", look);
        }
        let name = level_name(level);
        let numbers = || {
            level
                .label
                .iter()
                .filter_map(|part| if let LabelPart::Number(k) = part { Some(usize::from(*k)) } else { None })
        };
        let is_plain = |k: usize| list.levels.get(k).is_none_or(|level| level.kind == NumberKind::Decimal);
        // A number of another kind than the level itself has, or one that no program knows by name.
        let is_other = level.has_plain_numbers && !numbers().all(is_plain);
        let has_percent = shape.format.is_some()
            && level.label.iter().any(|part| matches!(part, LabelPart::Text(text) if text.contains('%')));
        if name.is_none() || is_other || has_percent || numbers().any(|k| k > at) {
            self.losses.add(What::List, How::Approximated, Place::Document);
        }
        out.say("style:num-format", if shape.shown == 0 { "" } else { name.unwrap_or("1") });
        if is_letter(name.filter(|_| shape.shown > 0)) {
            out.say("style:num-letter-sync", "true");
        }
        for (name, text) in [("style:num-prefix", &shape.before), ("style:num-suffix", &shape.behind)] {
            if !text.is_empty() {
                out.say(name, text);
            }
        }
        if let Some(format) = shape.format.as_ref().filter(|_| !has_percent) {
            out.say("loext:num-list-format", format);
        }
        // The standard has none that starts at 0: the first item says so.
        if level.start > 1 {
            out.say("text:start-value", &level.start.to_string());
        }
        if shape.shown > 1 {
            out.say("text:display-levels", &shape.shown.to_string());
        }
    }

    fn level_place(&mut self, level: &Level, out: &mut Tags) {
        out.start("style:list-level-properties")
            .say("text:list-level-position-and-space-mode", "label-alignment");
        match level.alignment {
            Alignment::Center => {
                out.say("fo:text-align", "center");
            }
            Alignment::Right => {
                out.say("fo:text-align", "end");
            }
            _ => {}
        }
        out.start("style:list-level-label-alignment").say(
            "text:label-followed-by",
            match level.after {
                LabelEnd::Tab => "listtab",
                LabelEnd::Space => "space",
                LabelEnd::Nothing => "nothing",
            },
        );
        let paras = &level.paras;
        if let Some(tab) = paras.tabs.as_ref().and_then(|tabs| tabs.first()) {
            out.say_length("text:list-tab-stop-position", tab.position);
        }
        if let Some(first) = paras.first_line {
            out.say_length("fo:text-indent", first);
        }
        if let Some(left) = paras.left {
            out.say_length("fo:margin-left", left);
        }
        out.end().end();
    }

    /// The name in the file of the list of an item, if there is such a level.
    pub(super) fn list_name(&self, item: Item) -> Option<&str> {
        let list = self.document.lists.get(item.list.0 as usize)?;
        let has_level = usize::from(item.level) < list.levels.len().min(List::MOST_LEVELS);
        self.list_names.get(item.list.0 as usize).filter(|_| has_level).map(String::as_str)
    }

    /// The list that new paragraphs of a style are in.
    pub(super) fn list_of_style(&self, style: Option<StyleId>) -> Option<Item> {
        let mut next = style;
        for _ in 0..self.document.styles.len() {
            let style = self.document.style(next?)?;
            if let Some(item) = style.item {
                return Some(item);
            }
            next = style.based_on;
        }
        None
    }

    /// Goes to the place in a list where an item starts, or out of all lists.
    pub(super) fn go_to_item(&mut self, item: Option<Item>, out: &mut Tags, flow: &mut Flow) {
        let Some(item) = item else {
            for _ in 0..flow.open.take().map_or(0, |(_, depth)| depth) {
                out.end().end();
            }
            out.line();
            return;
        };
        let depth = usize::from(item.level) + 1;
        let mut open = match flow.open {
            Some((list, open)) if list == item.list => open,
            _ => {
                self.go_to_item(None, out, flow);
                0
            }
        };
        while open >= depth {
            out.end();
            if open > depth {
                out.end();
            }
            open -= 1;
        }
        // It is in as many lists now as there are levels around it, and maybe in its own one.
        let has_list = flow.open.is_some_and(|(_, before)| before >= depth);
        for k in open..depth {
            if k == 0 && !has_list {
                let id = format!("list{}", self.id());
                out.start("text:list").say("xml:id", &id);
                out.say("text:style-name", &self.list_names[item.list.0 as usize]);
                if let Some(before) = flow.last.insert(item.list, id) {
                    out.say("text:continue-list", &before);
                }
            } else if !has_list {
                out.start("text:list");
            }
            out.start("text:list-item");
            if k + 1 == depth
                && let Some(start) = self.start_of(item, flow)
            {
                out.say("text:start-value", &start.to_string());
            }
        }
        flow.open = Some((item.list, depth));
    }

    /// Counts an item. Its number, if that is not the next one.
    fn start_of(&mut self, item: Item, flow: &mut Flow) -> Option<u32> {
        let list = &self.document.lists[item.list.0 as usize];
        let next = flow.counter.next(list, item.list, item.level).max(1);
        flow.counter.count(list, item).filter(|number| *number != next)
    }
}

/// The name of the kind of numbers of a level that shows them, or nothing for a sign.
fn level_name(level: &Level) -> Option<&'static str> {
    if level.label.iter().any(|part| matches!(part, LabelPart::Number(_))) {
        number_name(level.kind)
    } else {
        Some("")
    }
}
