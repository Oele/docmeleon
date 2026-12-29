//! Whether XML is what every program takes for that.

/// What is wrong with a part, strictly: our own reader lets much pass that others do not.
pub fn check_xml(xml: &str) -> Result<(), String> {
    let mut open: Vec<&str> = Vec::new();
    let mut had_root = false;
    let mut rest =
        xml.strip_prefix("<?xml ").map_or(xml, |rest| rest.split_once("?>").map_or("", |(_, rest)| rest));
    if let Some(c) = xml
        .chars()
        .find(|&c| c < ' ' && !matches!(c, '\t' | '\n' | '\r') || matches!(c, '\u{fffe}' | '\u{ffff}'))
    {
        return Err(format!("{c:?} cannot be in XML"));
    }
    while !rest.is_empty() {
        let (text, after) = rest.split_once('<').map_or((rest, None), |(text, after)| (text, Some(after)));
        check_references(text)?;
        if open.is_empty() && !text.trim().is_empty() {
            return Err(format!("text outside of the root: {text:.60}"));
        }
        let Some(after) = after else { break };
        // A ">" may stand in a value.
        let mut quote = None;
        let end = after.char_indices().find(|&(_, c)| match quote {
            Some(mark) => {
                quote = quote.filter(|_| c != mark);
                false
            }
            None => {
                quote = Some(c).filter(|c| matches!(c, '"' | '\''));
                c == '>'
            }
        });
        let Some((end, _)) = end else { return Err(format!("a tag that does not end: {after:.60}")) };
        let tag = &after[..end];
        rest = &after[end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            if open.pop() != Some(name) {
                return Err(format!("{name} ends, which is not the last that started"));
            }
            continue;
        }
        let (tag, is_empty) = tag.strip_suffix('/').map_or((tag, false), |tag| (tag, true));
        let (name, attributes) = tag.split_once(' ').unwrap_or((tag, ""));
        check_name(name)?;
        check_attributes(attributes).map_err(|error| format!("{name}: {error}"))?;
        if open.is_empty() && std::mem::replace(&mut had_root, true) {
            return Err(format!("a second root, {name}"));
        }
        if !is_empty {
            open.push(name);
        }
    }
    match open.last() {
        Some(name) => Err(format!("{name} does not end")),
        None if !had_root => Err("nothing in it".to_owned()),
        None => Ok(()),
    }
}

fn check_name(name: &str) -> Result<(), String> {
    let is_good = |c: char| c.is_alphanumeric() || matches!(c, ':' | '_' | '-' | '.');
    let is_name = name.starts_with(|c: char| c.is_alphabetic() || c == '_') && name.chars().all(is_good);
    if is_name { Ok(()) } else { Err(format!("{name:?} is no name")) }
}

fn check_attributes(mut rest: &str) -> Result<(), String> {
    let mut names = Vec::new();
    while !rest.trim_start().is_empty() {
        let (name, after) =
            rest.trim_start().split_once("=\"").ok_or_else(|| format!("no value: {rest:.60}"))?;
        let (value, after) = after.split_once('"').ok_or_else(|| format!("{name} has no end"))?;
        check_name(name)?;
        if names.contains(&name) {
            return Err(format!("{name} is there twice"));
        }
        if value.contains('<') || !(after.is_empty() || after.starts_with([' ', '\n'])) {
            return Err(format!("{name} has another end than it should: {value:.60}"));
        }
        check_references(value)?;
        names.push(name);
        rest = after;
    }
    Ok(())
}

/// Every "&" starts one of the five names that XML has, or a number.
fn check_references(text: &str) -> Result<(), String> {
    for after in text.split('&').skip(1) {
        let name = after.split_once(';').map_or("", |(name, _)| name);
        let is_number = || {
            let number = name.strip_prefix('#')?;
            let number = match number.strip_prefix('x') {
                Some(number) => u32::from_str_radix(number, 16),
                None => number.parse(),
            };
            char::from_u32(number.ok()?).filter(|&c| c >= ' ' || matches!(c, '\t' | '\n' | '\r'))
        };
        if !matches!(name, "amp" | "lt" | "gt" | "quot" | "apos") && is_number().is_none() {
            return Err(format!("\"&\" by itself: &{after:.20}"));
        }
    }
    Ok(())
}

#[test]
fn what_is_xml() {
    for good in ["<a/>", "<?xml version=\"1.0\"?>\n<a b=\"&lt;>\" c:d=\"\">e&#x20;<f/>g</a>\n"] {
        assert_eq!(check_xml(good), Ok(()));
    }
    for bad in [
        "",
        "a",
        "<a>",
        "<a></b>",
        "<a/><b/>",
        "<a/>b",
        "<a b=\"&\"/>",
        "<a>&b;</a>",
        "<a>&#1;</a>",
        "<a b=\"<\"/>",
        "<a b=\"\" b=\"\"/>",
        "<a b/>",
        "<a b=\"\"c=\"\"/>",
        "<a>\u{1}</a>",
        "<1/>",
        "<a",
    ] {
        assert!(check_xml(bad).is_err(), "{bad}");
    }
}
