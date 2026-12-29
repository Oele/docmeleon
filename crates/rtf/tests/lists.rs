//! Lists, one thing at a time. All of it is made by hand.

use docmeleon_core::{Error, How, Limits, What};
use docmeleon_rtf::{open, save};
use docmeleon_text::*;

fn read(rtf: &str) -> (Document, Vec<(What, How)>) {
    let (document, losses) = open(rtf.as_bytes(), &Limits::default()).unwrap();
    (document, losses.iter().map(|loss| (loss.what, loss.how)).collect())
}

fn write(document: &Document) -> (String, Vec<(What, How)>) {
    let (bytes, losses) = save(document, &Limits::default()).unwrap();
    (String::from_utf8(bytes).unwrap(), losses.iter().map(|loss| (loss.what, loss.how)).collect())
}

fn text(inlines: &[Inline]) -> String {
    let text = |inline: &Inline| match &inline.kind {
        InlineKind::Text(text) => text.clone(),
        InlineKind::Tab => "→".to_owned(),
        InlineKind::Bookmark(_) => "‹›".to_owned(),
        other => panic!("{other:?}"),
    };
    inlines.iter().map(text).collect()
}

/// Per paragraph its list and level, the number if that is said, its label and its text.
fn items(document: &Document) -> Vec<String> {
    let line = |block: &Block| {
        let Block::Paragraph(p) = block else { panic!() };
        let item = p.label.as_ref().and_then(|label| label.item);
        let start = |item: Item| item.start.map_or(String::new(), |n| format!("={n}"));
        let item =
            item.map_or("-".to_owned(), |item| format!("{}.{}{}", item.list.0, item.level, start(item)));
        format!("{item} {}|{}", text(p.typed_label()), text(&p.inlines))
    };
    document.sections.iter().flat_map(|section| &section.blocks).map(line).collect()
}

/// The document and the file that is written of it. Nothing may be lost, and it has to come to the same document.
fn again(rtf: &str) -> (Document, String) {
    let (document, lost) = read(rtf);
    assert!(lost.is_empty(), "{rtf}: {lost:?}");
    let (written, lost) = write(&document);
    assert!(lost.is_empty(), "{rtf}: {lost:?}");
    let (now, lost) = read(&written);
    assert!(lost.is_empty(), "{written}: {lost:?}");
    assert!(now == document, "{written}");
    (document, written)
}

/// A level that shows this, with these words as well.
fn level(text: &str, more: &str) -> String {
    format!(
        r"{{\listlevel\levelnfc0\levelfollow0\levelstartat1{{\leveltext {text};}}{{\levelnumbers;}}{more}}}"
    )
}

/// A list of two levels, "1." and "1.a)".
fn list(id: i32) -> String {
    let (one, two) =
        (level(r"\'02\'00.", r"\b\fi-360\li720"), level(r"\'04\'00.\'01)", r"\levelnfcn4\li1440"));
    format!(r"{{\list\listtemplateid-1\listhybrid{one}{two}{{\listname ;}}\listid{id}}}")
}

fn file(lists: &str, uses: &str, text: &str) -> String {
    let fonts = r"{\fonttbl{\f0 Times;}{\f1\fcharset2 Symbol;}}";
    format!(r"{{\rtf1{fonts}{{\*\listtable{lists}}}{{\*\listoverridetable{uses}}}{text}}}")
}

fn one_use(id: i32, number: i32) -> String {
    format!(r"{{\listoverride\listid{id}\listoverridecount0\ls{number}}}")
}

#[test]
fn a_list_as_word_writes_it() {
    let label = |text: &str| format!(r"{{\listtext\pard\plain\b {text}\tab}}");
    let text = [
        format!(r"{}\pard\plain\fi-360\li720\ls1\ilvl0 a\par", label("1.")),
        format!(r"{}\pard\plain\li1440\ls1\ilvl1 b\par", label("1.a)")),
        format!(r"{}c\par", label("1.b)")),
        format!(r"{}\pard\plain\fi-360\li720\ls1\ilvl0 d\par", label("2.")),
        r"\pard\plain between\par".to_owned(),
        format!(r"{}\pard\plain\li1440\ls1\ilvl1 e\par", label("2.a)")),
    ];
    let (document, written) =
        again(&file(&(list(7) + &list(8)), &(one_use(8, 2) + &one_use(7, 1)), &text.concat()));
    let expected = ["0.0 1.→|a", "0.1 1.a)→|b", "0.1 1.b)→|c", "0.0 2.→|d", "- |between", "0.1 2.a)→|e"];
    assert_eq!(items(&document), expected);
    // The other list has no items.
    let [list] = &document.lists[..] else { panic!() };
    let [one, two] = &list.levels[..] else { panic!() };
    assert_eq!((one.chars.bold, two.kind, two.start), (Some(true), NumberKind::LowerLetter, 1));
    assert_eq!(
        two.label,
        [
            LabelPart::Number(0),
            LabelPart::Text(".".into()),
            LabelPart::Number(1),
            LabelPart::Text(")".into())
        ]
    );
    // Word has one level or nine. Programs that know lists do not show the text of a label.
    assert_eq!(written.matches(r"\listlevel").count(), 9);
    assert!(written.contains(r"\li1440\ls1\ilvl1\fs24{\listtext{\plain\fs24\b 1.a)}"), "{written}");
}

/// Word does not say what stands before an item if it shows nothing there. Other programs leave it out always.
#[test]
fn labels_that_the_file_does_not_say() {
    let text = r"\pard\plain\ls1 a\par\pard\plain\ls1\ilvl1 b\par";
    let (document, _) = again(&file(&list(7), &one_use(7, 1), text));
    assert_eq!(items(&document), ["0.0 1.→|a", "0.1 1.a)→|b"]);
    // A level of which nothing shows.
    let nothing = r"{\list{\listlevel\levelnfc255\levelfollow2{\leveltext\'00;}{\levelnumbers;}}\listid7}";
    let (document, _) = read(&file(nothing, &one_use(7, 1), text));
    assert_eq!(items(&document), ["0.0 |a", "- |b"]);
}

/// A use of a list can begin it again, but only at its first item.
#[test]
fn a_list_that_begins_again() {
    let again_at = |number: i32, start: i32| {
        let level = format!(r"{{\lfolevel\listoverridestartat\levelstartat{start}}}");
        format!(r"{{\listoverride\listid7\listoverridecount1{level}\ls{number}}}")
    };
    let item = |number: i32| format!(r"\pard\plain\ls{number} a\par");
    let text = [1, 1, 2, 2, 1, 2, 3].map(item).concat();
    let (document, written) =
        again(&file(&list(7), &(one_use(7, 1) + &again_at(2, 5) + &again_at(3, 1)), &text));
    let expected = ["0.0 1.", "0.0 2.", "0.0=5 5.", "0.0 6.", "0.0 7.", "0.0 8.", "0.0=1 1."];
    assert_eq!(items(&document), expected.map(|item| format!("{item}→|a")));
    // Other programs than Word do not know that, so each beginning is a list by itself.
    assert_eq!(written.matches(r"{\list\").count(), 3);
    assert!(!written.contains("listoverridestartat"));
    assert!(written.contains(r"\levelstartat5"));
}

/// A level that a use of a list changes makes it another list, though both count together.
#[test]
fn a_level_that_is_otherwise_in_a_use() {
    let own = format!(
        r"{{\listoverride\listid7\listoverridecount1{{\lfolevel\listoverrideformat{}}}\ls2}}",
        level(r"\'03(\'00)", "")
    );
    let text = r"\pard\plain\ls1 a\par\pard\plain\ls2 b\par\pard\plain\ls2 c\par\pard\plain\ls1 d\par";
    let (document, _) = again(&file(&list(7), &(one_use(7, 1) + &own), text));
    assert_eq!(document.lists.len(), 2);
    assert_eq!(items(&document), ["0.0 1.→|a", "1.0=2 (2)→|b", "1.0 (3)→|c", "0.0=4 4.→|d"]);
}

/// Every text counts by itself: a note does not go on with the list of the main text.
#[test]
fn a_list_in_a_note() {
    let text = r"\pard\plain\ls1 a{\footnote\pard\plain\ls1 x\par\pard\plain\ls1 y}\par\pard\plain\ls1 b\par";
    let (document, _) = again(&file(&list(7), &one_use(7, 1), text));
    let note = Document {
        sections: vec![Section { blocks: document.notes[0].blocks.clone(), ..Section::default() }],
        ..Document::default()
    };
    assert_eq!(items(&note), ["0.0 1.→|x", "0.0 2.→|y"]);
    let Block::Paragraph(last) = &document.sections[0].blocks[1] else { panic!() };
    assert_eq!(text_of_label(last), "2.→");
}

fn text_of_label(p: &Paragraph) -> String {
    text(p.typed_label())
}

/// The numbers around an item may be of a level that no item has had. That has its first number then.
#[test]
fn a_list_that_begins_with_a_deeper_level() {
    let text = r"\pard\plain\ls1\ilvl1 a\par\pard\plain\ls1 b\par\pard\plain\ls1\ilvl1 c\par";
    let (document, _) = again(&file(&list(7), &one_use(7, 1), text));
    assert_eq!(items(&document), ["0.1 1.a)→|a", "0.0 2.→|b", "0.1 2.a)→|c"]);
}

#[test]
fn a_style_that_is_an_item() {
    let styles = r"{\stylesheet{\s0 Normal;}{\s1\ls1\ilvl1 item;}{\s2\ls9 none;}}";
    let text = r"\pard\plain\s1\ls1\ilvl1 a\par\pard\plain\s1 b\par";
    let (document, written) = again(&file(&list(7), &one_use(7, 1), &format!("{styles}{text}")));
    let item = |i: usize| document.styles[i].item;
    assert_eq!(
        [item(0), item(1), item(2)],
        [None, Some(Item { list: ListId(0), level: 1, start: None }), None]
    );
    assert!(written.contains(r"\ls1\ilvl1\fs24\snext2 item;"), "{written}");
    // Two styles of the first level: LibreOffice shows no labels in the paragraphs of the second if both say `\ilvl0`.
    let styles = r"{\stylesheet{\s0 Normal;}{\s1\ls1\ilvl0 one;}{\s2\ls1\ilvl0 two;}}";
    let text = r"\pard\plain\s1\ls1\ilvl0 a\par\pard\plain\s2\ls1\ilvl0 b\par";
    assert!(!again(&file(&list(7), &one_use(7, 1), &format!("{styles}{text}"))).1.contains(r"\ilvl"));
    // But it takes the level of the style where the paragraph does not say its own.
    let styles = r"{\stylesheet{\s0 Normal;}{\s1\ls1\ilvl1 one;}{\s2\sbasedon1 two;}}";
    let text = r"\pard\plain\s1\ls1 a\par\pard\plain\s2\ls1 b\par";
    let written = again(&file(&list(7), &one_use(7, 1), &format!("{styles}{text}"))).1;
    assert_eq!(written.matches(r"\ls1\ilvl0").count(), 2, "{written}");
    // A paragraph says itself what it is an item of.
    assert_eq!(items(&document), ["0.1 1.a)→|a", "- |b"]);
}

/// The text of a label may be that of an older number, or be typed over. It stays, as text.
#[test]
fn a_label_that_is_not_what_the_list_shows() {
    let text = r"\pard\plain\ls1 a\par{\listtext 1.\tab}\pard\plain\ls1 b\par\pard\plain\ls1 c\par";
    let (document, lost) = read(&file(&list(7), &one_use(7, 1), text));
    assert_eq!(
        (items(&document), lost),
        (["0.0 1.→|a", "0.0 1.→|b", "0.0 3.→|c"].map(String::from).to_vec(), vec![])
    );
    let (written, lost) = write(&document);
    assert_eq!(lost, [(What::List, How::Replaced)]);
    assert_eq!(items(&read(&written).0), ["0.0 1.→|a", "- |1.→b", "0.0=3 3.→|c"]);
}

#[test]
fn labels_without_a_list() {
    let told = (What::List, How::Replaced);
    // Word 6 has no tables of lists.
    let word6 = r"{\rtf1{\fonttbl{\f0 Times;}{\f1 Symbol;}}{\pntext\f1\'b7\tab}{\*\pn\pnlvlblt\pnf1{\pntxtb\'b7}}a\par}";
    let (document, lost) = read(word6);
    assert_eq!((items(&document), lost), (vec!["- \u{f0b7}→|a".to_owned()], vec![told]));
    let (written, lost) = write(&document);
    assert_eq!((items(&read(&written).0), lost), (vec!["- |\u{f0b7}→a".to_owned()], vec![told]));
    for (uses, words) in [
        (one_use(9, 1), r"\ls1"),
        (one_use(7, 1), r"\ls2"),
        (one_use(7, 1), r"\ls0"),
        (one_use(7, 1), r"\ls1\ilvl2"),
        (one_use(7, 1), r"\ls1\ilvl-1"),
    ] {
        let (document, lost) =
            read(&file(&list(7), &uses, &format!(r"{{\listtext 1.\tab}}{words} a\par{words} b")));
        assert_eq!(
            (items(&document), lost),
            (vec!["- 1.→|a".to_owned(), "- |b".to_owned()], vec![told]),
            "{words}"
        );
        assert!(document.lists.is_empty());
    }
    // Behind other text it is a part of that.
    let (document, _) = read(&file(&list(7), &one_use(7, 1), r"\ls1 a{\listtext 1.\tab}b\par"));
    assert_eq!(items(&document), ["0.0 1.→|a1.→b"]);
    // But a place with a name is no text.
    let (document, _) =
        again(&file(&list(7), &one_use(7, 1), r"\ls1{\*\bkmkstart x}{\*\bkmkend x}{\listtext 1.\tab}b\par"));
    assert_eq!(items(&document), ["0.0 1.→|‹›‹›b"]);
}

/// The font of a level comes after its text.
#[test]
fn signs() {
    let sign = |text: &str, words: &str| {
        format!(r"{{\list{{\listlevel\levelnfc23{{\leveltext {text}}}{{\levelnumbers;}}{words}}}\listid7}}")
    };
    let label = |list: &str| {
        let (document, written) = again(&file(list, &one_use(7, 1), r"\pard\plain\ls1 a\par"));
        assert!(written.contains(r"\levelnfc23\levelnfcn23"), "{written}");
        items(&document).remove(0)
    };
    for text in [r"\'01\'b7;", r"\'01\u-3913 ?;", r"\'01\u183 ?;"] {
        assert_eq!(label(&sign(text, r"\f1")), "0.0 \u{f0b7}→|a", "{text}");
    }
    assert_eq!(label(&sign(r"\'01\'95;", r"\f0")), "0.0 •→|a");
    assert_eq!(label(&sign(r"\'01\'95;", r"\levelfollow1\f0")), "0.0 • |a");
    assert_eq!(label(&sign(r"\'01\'95;", r"\levelfollow2\f0")), "0.0 •|a");
    // The set of characters of a Russian file is not that of its signs.
    let rtf = file(&sign(r"\'01\'d8;", r"\f1"), &one_use(7, 1), r"\pard\plain\ls1 a\par")
        .replace(r"\rtf1", r"\rtf1\ansicpg1251");
    assert_eq!(items(&read(&rtf).0), ["0.0 \u{f0d8}→|a"]);
    // There is no telling what a sign with a number in it shows.
    let (document, lost) =
        read(&file(&sign(r"\'02\'00.;", r"\f0"), &one_use(7, 1), r"\pard\plain\ls1 a\par"));
    assert_eq!((items(&document), lost), (vec!["- |a".to_owned()], vec![]));
}

#[test]
fn numbers_that_the_model_has_not() {
    let rare = format!(r"{{\list{}\listid7}}", level(r"\'01\'00", r"\levelnfcn10"));
    let (document, lost) = read(&file(&rare, &one_use(7, 1), r"{\listtext x\tab}\pard\plain\ls1 a\par"));
    assert_eq!(
        (items(&document), lost),
        (vec!["0.0 x→|a".to_owned()], vec![(What::List, How::Approximated)])
    );
}

/// A program may write the number of a list without its sign.
#[test]
fn large_numbers_of_lists() {
    let lists = list(1).replace(r"\listid1", r"\listid4294967294")
        + &list(2).replace(r"\listid2", r"\listid4294967295");
    let uses = one_use(-2, 1) + &one_use(-1, 2).replace("-1", "4294967295");
    let (document, _) = again(&file(&lists, &uses, r"\pard\plain\ls1 a\par\pard\plain\ls2 b\par"));
    assert_eq!(items(&document), ["0.0 1.→|a", "1.0 1.→|b"]);
}

/// What another program or another format made of a list.
#[test]
fn lists_that_word_can_not_have() {
    let part = |text: &str| vec![LabelPart::Text(text.to_owned())];
    let of = |levels: Vec<Level>, level: u8, shown: &str| {
        let item = Item { list: ListId(0), level, start: None };
        let label = Label { inlines: vec![Inline::text(shown)], item: Some(item) };
        let p = Paragraph { label: Some(label), inlines: vec![Inline::text("a")], ..Paragraph::default() };
        let section = Section { blocks: vec![Block::Paragraph(p)], ..Section::default() };
        let lists = vec![List { levels, own: vec![] }];
        let (written, lost) = write(&Document { lists, sections: vec![section], ..Document::default() });
        (items(&read(&written).0).remove(0), lost)
    };
    let sign = |text: &str| Level { label: part(text), after: LabelEnd::Nothing, ..Level::default() };
    assert_eq!(of(vec![sign("-")], 0, "-"), ("0.0 -|a".to_owned(), vec![]));
    let replaced = vec![(What::List, How::Replaced)];
    // Ten levels, and one that shows a whole story.
    assert_eq!(of(vec![sign("-"); 10], 9, "-"), ("- |-a".to_owned(), replaced.clone()));
    assert_eq!(of(vec![sign("-"); 10], 8, "-"), ("0.8 -|a".to_owned(), vec![]));
    let long = "-".repeat(300);
    assert_eq!(of(vec![sign(&long)], 0, &long), (format!("- |{long}a"), replaced));
}

/// Tables that say much with little do not take more than their share.
#[test]
fn large_tables() {
    let limits = Limits { memory: 40_000_000, ..Limits::default() };
    let outcome = |rtf: &str| match open(rtf.as_bytes(), &limits) {
        Ok((document, _)) => Ok(save(&document, &limits).map(|_| ())),
        Err(error) => Err(error),
    };
    let tabs = r"\tx9".repeat(2000);
    let rtf = file(
        &format!(r"{{\list{}\listid7}}", level(r"\'02\'00.", &tabs)),
        &(1..9000)
            .map(|n| {
                format!(
                    r"{{\listoverride\listid7{{\lfolevel\listoverrideformat{}}}\ls{n}}}",
                    level(r"\'01-", "")
                )
            })
            .collect::<String>(),
        &(1..9000).map(|n| format!(r"\ls{n} a\par")).collect::<String>(),
    );
    assert!(matches!(outcome(&rtf), Ok(Ok(())) | Ok(Err(Error::Limit(_))) | Err(Error::Limit(_))));
    // Each item begins its list again, more often than there may be lists.
    let restarts =
        |n: i32| format!(r"{{\listoverride\listid7{{\lfolevel\listoverridestartat\levelstartat1}}\ls{n}}}");
    let rtf = file(
        &list(7),
        &(1..4000).map(restarts).collect::<String>(),
        &(1..4000).map(|n| format!(r"\ls{n} a\par")).collect::<String>(),
    );
    let (document, _) = read(&rtf);
    let (written, lost) = write(&document);
    assert_eq!(lost, [(What::List, How::Replaced)]);
    assert_eq!(items(&read(&written).0)[3998], "- |1.→a");
}
