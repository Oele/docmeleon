//! What files by Word have that changes where text stands, one thing at a time. All of it is made by hand.

use docmeleon_core::{How, Length, Limits, What};
use docmeleon_rtf::{open, save};
use docmeleon_text::*;

fn read(rtf: &str) -> Document {
    open(rtf.as_bytes(), &Limits::default()).unwrap().0
}

/// What of this file is told as lost.
fn told(rtf: &str) -> Vec<(What, How)> {
    let losses = open(rtf.as_bytes(), &Limits::default()).unwrap().1;
    losses.iter().map(|loss| (loss.what, loss.how)).collect()
}

/// The file that is written of the document in this one. It has to come to the same document.
fn again(rtf: &str) -> String {
    let document = read(rtf);
    let (bytes, losses) = save(&document, &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{rtf}: {losses:?}");
    let written = String::from_utf8(bytes).unwrap();
    assert_eq!(read(&written), document, "{written}");
    written
}

fn has(rtf: &str, words: &[&str], not: &[&str]) {
    let written = again(rtf);
    words.iter().for_each(|word| assert!(written.contains(word), "{word} is not in {written}"));
    not.iter().for_each(|word| assert!(!written.contains(word), "{word} is in {written}"));
}

/// Word leaves out what is the default; other programs have other defaults.
#[test]
fn margins_that_go_without_saying() {
    has(r"{\rtf1\margr1440 a}", &[r"\paperw12240\paperh15840\margl1800\margr1440\margt1440"], &[]);
}

#[test]
fn options_for_the_layout() {
    // What a document of another format has too.
    has(r"{\rtf1\dntblnsbdb a  b}", &[r"\dntblnsbdb"], &[]);
    assert!(read(r"{\rtf1\dntblnsbdb a  b}").own.is_empty());
    assert!(read(r"{\rtf1 a b}").own.is_empty());
    // Without the word two spaces are wider, so it is not added.
    has(r"{\rtf1 a  b}", &[], &[r"\dntblnsbdb"]);
    has(r"{\rtf1\htmautsp\noxlattoyen0 a}", &[r"\htmautsp"], &[r"\dntblnsbdb", "noxlattoyen"]);
    has(r"{\rtf1\nofeaturethrottle1\nouicompat a}", &[r"\nouicompat"], &["throttle"]);
}

/// LibreOffice always writes both.
#[test]
fn words_that_are_not_parted() {
    let styles = r"{\stylesheet{\s0\hyphpar0 Normal;}{\s1\hyphpar1 text;}}";
    let text = r"\pard\plain\s0\hyphpar0 a\par\pard\plain\s1 b\par";
    let written = again(&format!(r"{{\rtf1{styles}\hyphauto1{text}}}"));
    assert_eq!(written.matches(r"\hyphpar0").count(), 2, "{written}");
    // It means nothing in other documents.
    for auto in ["", r"\hyphauto0"] {
        has(&format!(r"{{\rtf1{styles}{auto}\hyphcaps0\hyphconsec2{text}}}"), &[], &["hyph"]);
    }
    let how = [r"\hyphcaps0", r"\hyphconsec2", r"\hyphhotz425"];
    has(&format!(r"{{\rtf1{}\hyphauto1 a}}", how.concat()), &how, &[]);
}

/// A section begins with what the one before it had, so a file may say all columns again.
#[test]
fn columns_that_are_not_as_wide() {
    let (one, two) =
        (r"\colno1\colw3000\colsr200\colno2\colw5000", r"\colno1\colw4000\colsr99\colno2\colw4500");
    has(&format!(r"{{\rtf1\cols2{one} a\sect\cols2{two} b\sect\cols2 c}}"), &[one, two], &[]);
    // The order is that of their numbers.
    has(r"{\rtf1\cols2\colno2\colw5000\colno1\colw3000\colsr200 a}", &[one], &[]);
    // A column by itself is as wide as the page, and what is said of no column is of none.
    has(&format!(r"{{\rtf1\cols2{one} a\sect\cols1 b}}"), &[one], &[r"\cols1\colsx720\colno"]);
    has(r"{\rtf1\cols2\colw3000 a}", &[], &[r"\colno", r"\colw"]);
    // More widths than are of use, and fewer.
    for (rtf, is_lost) in [
        (format!(r"{{\rtf1\cols2{one}\colno3\colw70 a}}"), false),
        (format!(r"{{\rtf1\cols3{one} a}}"), true),
        (r"{\rtf1\cols2\colno2\colw3000 a}".to_owned(), true),
    ] {
        assert_eq!(told(&rtf), [(What::Section, How::Approximated)][..usize::from(is_lost)], "{rtf}");
        assert_eq!(again(&rtf).contains(one), !is_lost, "{rtf}");
        assert!(!again(&rtf).contains(r"\colno3"), "{rtf}");
    }
    // The document can have got other columns since.
    let mut document = read(&format!(r"{{\rtf1\cols2{one} a}}"));
    document.sections[0].columns.count = 3;
    let (bytes, losses) = save(&document, &Limits::default()).unwrap();
    assert!(!losses.is_empty() && !String::from_utf8(bytes).unwrap().contains(r"\colno"));
}

/// The font of spaces that are wider is that of letters of East Asia.
#[test]
fn the_default_font_for_east_asia() {
    let fonts = r"{\fonttbl{\f0 Times;}{\f1 Arial;}{\f2 Times;}}";
    has(&format!(r"{{\rtf1\deff0\stshfdbch2{fonts}a  b}}"), &[r"\deff0\stshfdbch0"], &[r"\dntblnsbdb"]);
    let other = [r"\deff0\stshfdbch1", r"{\f1\fnil\fcharset0 Arial;}"];
    has(&format!(r"{{\rtf1\deff0\stshfdbch1{fonts}a  b}}"), &other, &[r"\dntblnsbdb"]);
    let theme = r"{\rtf1\deff0\stshfdbch5{\fonttbl{\f0 Times;}{\fdbminor\f5 Arial;}}a  b}";
    has(theme, &[], &[r"\stshfdbch", r"\dntblnsbdb"]);
    has(&format!(r"{{\rtf1\deff0\stshfdbch7{fonts}a  b}}"), &[], &[r"\stshfdbch", r"\dntblnsbdb"]);
    has(&format!(r"{{\rtf1\deff0\stshfdbch0{fonts}a b}}"), &[], &[r"\stshfdbch"]);
}

/// LibreOffice forgets the indents of what follows if the paragraph itself says it.
#[test]
fn a_raised_mark_of_a_paragraph() {
    let written = [r"{\super\par}", r"\pard\plain\li720\fs24{\plain\fs24\super 4}{\plain\fs24 a}\par"];
    has(r"{\rtf1\pard\plain{\super\par}\pard\li720{\super 4}a\par}", &written, &[r"\super\par\pard"]);
    has(r"{\rtf1\trowd\cellx900\pard\intbl{\super\cell}\row}", &[r"{\super\cell}"], &[]);
}

/// LibreOffice takes the width of double spaces from the font that the style names.
#[test]
fn a_style_that_names_the_default_font() {
    let file = |style: &str, text: &str| {
        format!(
            r"{{\rtf1\deff1{{\fonttbl{{\f0 Times;}}{{\f1 Arial;}}}}{{\stylesheet{{{style} Normal;}}{{\s1\f0 other;}}}}{text}}}"
        )
    };
    let named = [r"{\s1\f0\fs24\snext1 Normal;}"];
    has(&file(r"\s0\f1", r"\pard\plain\f1 a  b\par"), &named, &[r"\dntblnsbdb"]);
    for (style, text) in
        [(r"\s0", "a  b"), (r"\s0\f1", "a b"), (r"\s0\f1", r"\dntblnsbdb\pard\plain\f1 a  b\par")]
    {
        has(&file(style, text), &[r"{\s1\fs24\snext1 Normal;}"], &[]);
    }
}

/// The capitals of a style stay in LibreOffice unless the text says otherwise.
#[test]
fn what_a_style_has_and_the_text_has_not() {
    let styles = r"{\stylesheet{\s0 Normal;}{\s1\sb240\b\caps\ul\sbasedon0 head;}{\s2\sbasedon1 plain;}{\*\cs3\i\additive em;}}";
    let written =
        again(&format!(r"{{\rtf1{styles}\pard\plain\s1\sb240\b\caps\ul A{{\caps0 b}}{{\plain\cs3 c}}\par}}"));
    assert!(written.contains(r"\b\ul\fs24\caps0 b}") || written.contains(r"\caps0 b}"), "{written}");
    assert!(written.contains(r"\cs4\fs24\b0\i0\ulnone\caps0 c}"), "{written}");
    assert!(written.contains(r"{\s3\sb0\fs24\b0\ulnone\caps0\sbasedon2"), "{written}");
    // And it is said only then.
    has(r"{\rtf1{\stylesheet{\s1\b head;}}\pard\plain\s1\b a\par}", &[], &[r"\i0", r"\caps0", r"\sb0"]);
}

/// Some program has written `\tab` in the numbers of lists as a tab and two letters.
#[test]
fn a_tab_that_went_wrong_in_a_list() {
    let texts = |rtf: &str| -> Vec<String> {
        let (document, _) = open(rtf.as_bytes(), &Limits::default()).unwrap();
        let blocks = document.sections[0].blocks.iter();
        let text = |inline: &Inline| match &inline.kind {
            InlineKind::Text(text) => text.clone(),
            InlineKind::Tab => "→".to_owned(),
            other => panic!("{other:?}"),
        };
        let paragraph = |block: &Block| match block {
            Block::Paragraph(p) => p.inlines.iter().map(text).collect(),
            Block::Table(_) => panic!(),
        };
        blocks.map(paragraph).collect()
    };
    let rtf = "{\\rtf1{\\pntext\\pard\\plain 1.\tab}about\\par{\\pntext\\'b7\tab}{b}\\par\\pard c\tab\\par{\\pntext 2.\\tab}d\tab}";
    assert_eq!(texts(rtf), ["1.→about", "·→b", "c→ab", "2.→d→ab"]);
}

/// Word gives such a field no result, and shows the character. Other formats need it as text.
#[test]
fn symbols_have_a_result() {
    let fonts = r"{\fonttbl{\f0 Times;}{\f1\fcharset2 Symbol;}{\f2 Arial;}}";
    let result = |said: &str, result: &str| {
        let field = format!(r"{{\field{{\*\fldinst {{\b SYMBOL {said}}}}}{{\fldrslt{result}}}}}");
        let rtf = format!(r"{{\rtf1\ansi\deff0{fonts}\fs30 60{field}C\par}}");
        let document = read(&rtf);
        // It is not written, as LibreOffice would show it twice.
        assert_eq!(again(&rtf).contains(r"{\fldrslt}"), result != " x");
        let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
        let [_, Inline { kind: InlineKind::Field(field), .. }, _] = &p.inlines[..] else { panic!("{p:?}") };
        assert!(matches!(&field.kind, FieldKind::Word(word) if word.starts_with("SYMBOL")));
        let [Inline { kind: InlineKind::Text(text), props, .. }] = &field.result[..] else {
            panic!("{field:?}")
        };
        (text.clone(), props.font.as_deref().map(str::to_owned), props.size, props.bold)
    };
    let is = |text: &str, font: Option<&str>, points, bold| {
        (text.to_owned(), font.map(str::to_owned), Some(Length::points(points)), bold)
    };
    let degree = r#"176 \\f "Symbol" \\s 10"#;
    assert_eq!(result(degree, r"\f1\fs20"), is("\u{f0b0}", Some("Symbol"), 10, Some(true)));
    assert_eq!(result(r#"167 \\f "Arial""#, ""), is("§", Some("Arial"), 15, Some(true)));
    assert_eq!(result("8364", ""), is("€", None, 15, Some(true)));
    assert_eq!(result(degree, " x"), is("x", None, 15, None));
    // The font is there with letters and with signs, and the field was read with the first.
    let fonts = r"{\fonttbl{\f1\fcharset0 Symbol;}}";
    let field = r#"{\field{\*\fldinst SYMBOL 176 \\f "Symbol"}{\fldrslt}}"#;
    assert!(again(&format!(r"{{\rtf1{fonts}\f1\u-3999?{field}\par}}")).contains(r"\'b0}}"));
    // A field in text that was taken out goes with it.
    for (instruction, shown) in [("PAGE", "3"), (r#"SYMBOL 65 \\f "Arial""#, "")] {
        let rtf = format!(
            r"{{\rtf1 a{{\deleted b{{\field{{\*\fldinst {instruction}}}{{\fldrslt {shown}}}}}}}\par}}"
        );
        let (document, losses) = open(rtf.as_bytes(), &Limits::default()).unwrap();
        let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
        assert_eq!(p.inlines.len(), 1, "{rtf}");
        assert!(
            losses.iter().all(|loss| (loss.what, loss.how) == (What::Revision, How::Dropped)),
            "{losses:?}"
        );
    }
}

/// Word 6 to 97 puts a star before the style of a piece of text. It is no reason to skip the text.
#[test]
fn a_style_with_a_star() {
    let styles = r"{\stylesheet{\s0 Normal;}{\*\cs1\b em;}}";
    let link = r#"{\field{\*\fldinst HYPERLINK "http://example.org"}{\fldrslt{{\*\cs1\b link}}}}"#;
    let document = read(&format!(r"{{\rtf1{styles}a {{\plain \*\cs1\b one}} {{\*\cs1\b two}} {link}\par}}"));
    let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
    let mut styled = Vec::new();
    for inline in &p.inlines {
        let inlines = if let InlineKind::Field(field) = &inline.kind {
            &field.result[..]
        } else {
            std::slice::from_ref(inline)
        };
        for inline in inlines {
            if let (InlineKind::Text(text), Some(_)) = (&inline.kind, inline.style) {
                styled.push(text.as_str());
            }
        }
    }
    assert_eq!(styled, ["one", "two", "link"]);
    // Nor to skip where a link goes, or a part of a formula.
    let rtf = r#"{\rtf1{\field{\*\fldinst {\*\cs15\ul HYPERLINK "http://example.org/x"}}{\fldrslt link}}}"#;
    has(rtf, &[r#"HYPERLINK "http://example.org/x""#], &[]);
    has(&format!(r"{{\rtf1{styles}{{\*\moMath{{\mr{{\*\cs1\b x}}}}}}}}"), &[r"\cs2\fs24\b x}"], &[]);
}

/// Rows of different widths. LibreOffice needs to be told.
#[test]
fn rows_that_end_elsewhere() {
    let rows = r"{\rtf1\trowd\trleft100\cellx1000\cellx2000\pard\intbl a\cell b\cell\row\trowd\trleft0\cellx2500\pard\intbl c\cell\row\pard d}";
    let written = again(rows);
    let row = |n: usize| written.split(r"\trowd").nth(n).unwrap().split(r"\pard").next().unwrap();
    assert!(row(1).contains(r"\trftsWidthB3\trwWidthB100\trftsWidthA3\trwWidthA500\cellx1000"), "{written}");
    assert!(!row(2).contains("Width"), "{written}");
}

#[test]
fn a_table_with_a_place_of_its_own() {
    let row = |place: &str| format!(r"\trowd{place}\cellx1000\pard\intbl a\cell\row");
    let lost = (What::Table, How::Dropped);
    for place in
        [r"\tphmrg\tpvpg\tposx500\tposy-20\tdfrmtxtLeft180", r"\tposxc", r"\tposnegy100", r"\tpvpara"]
    {
        let rtf = format!(r"{{\rtf1{}{}\pard b}}", row(place), row(""));
        assert_eq!(told(&rtf), [lost], "{rtf}");
    }
}

/// Footers of Word often have the page number in a frame of its own.
#[test]
fn paragraphs_out_of_the_flow() {
    let rtf = r"{\rtf1{\footer\pard\pvpara\phmrg\phpg\posxr\posy0\absw500 7\par\pard a\par}b}";
    has(rtf, &[r"\pvpara\phpg\posxr\posy0\absw500"], &[r"\phmrg"]);
    let document = read(rtf);
    let Some([Block::Paragraph(number), Block::Paragraph(text)]) =
        document.sections[0].footers.other.as_deref()
    else {
        panic!()
    };
    assert_eq!((number.own.len(), number.own[0].key, text.own.len()), (1, "frame", 0));
    // A style may say it.
    has(r"{\rtf1{\stylesheet{\s1\pvpg\posy100 a;}}b}", &[r"{\s1\pvpg\posy100"], &[]);
}

#[test]
fn room_that_the_program_decides_on() {
    let rtf = r"{\rtf1\pard\sb100\sa100\sbauto1\saauto1 a\par\pard\sb100\sbauto0 b\par}";
    has(rtf, &[r"\sb100\sa100\sbauto1\saauto1"], &[]);
    let mut document = read(rtf);
    let Block::Paragraph(p) = &mut document.sections[0].blocks[0] else { panic!() };
    assert_eq!(p.props.above, Some(Length::twips(100)));
    // If the room is another now, that holds.
    p.props.above = Some(Length::twips(300));
    let written = String::from_utf8(save(&document, &Limits::default()).unwrap().0).unwrap();
    assert!(written.contains(r"\sb300\sa100\saauto1"), "{written}");
}

#[test]
fn pages_and_lines_of_a_section() {
    let rtf = r"{\rtf1\pgnlcrm\linemod5\linex300\vertalc\sectlinegrid360 a\sect\sectd\linex0\cols2\colno1\colw100\colsr50\colno2\colw200 b\sect\sectd c}";
    let mut document = read(rtf);
    let keys: Vec<Vec<_>> =
        document.sections.iter().map(|section| section.own.iter().map(|own| own.key).collect()).collect();
    assert_eq!(keys, [vec!["section"], vec!["columns"], vec![]]);
    has(
        rtf,
        &[r"\pgnlcrm\linemod5\linex300\vertalc", r"\colno1\colw100\colsr50\colno2\colw200"],
        &["linegrid"],
    );
    document.sections[1].columns.count = 3;
    let written = String::from_utf8(save(&document, &Limits::default()).unwrap().0).unwrap();
    assert!(written.contains(r"\cols3") && !written.contains(r"\colno"), "{written}");
}

/// Without a result there is only the instruction to say how it looks.
#[test]
fn a_field_that_has_no_result() {
    let document = read(
        r"{\rtf1\fs20{\field{\*\fldinst{\fs30 SEQ a}}{\fldrslt}}{\field{\*\fldinst{\fs30 SEQ a}}{\fldrslt 1}}}",
    );
    let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
    let sizes: Vec<_> = p.inlines.iter().map(|inline| inline.props.size).collect();
    assert_eq!(sizes, [Some(Length::points(15)), Some(Length::points(10))]);
}

/// The model says that footnotes are at the bottom of the page and endnotes at the end.
#[test]
fn where_notes_stand() {
    has(r"{\rtf1 a}", &[r"\ftnbj\aenddoc"], &[]);
    has(r"{\rtf1\enddoc\ftnrestart\aftnnar a}", &[r"\ftnbj\aenddoc"], &["ftnrestart", "aftnnar"]);
    has(r"{\rtf1\enddoc\aftnnar a\chftn{\footnote b}}", &[r"\aenddoc", r"\enddoc"], &[r"\ftnbj", "aftnnar"]);
    has(
        r"{\rtf1\aendnotes\aftnnar a\chftn{\footnote\ftnalt b}}",
        &[r"\ftnbj\aendnotes\aftnnar"],
        &["aenddoc"],
    );
}

/// A section can number its notes in a way of its own.
#[test]
fn notes_of_a_section() {
    let note = r"\chftn{\footnote b}";
    let numbers = r"\sftnstart5\sftntj\sftnrestart\sftnnalc";
    has(&format!(r"{{\rtf1\sectd{numbers} a{note}\sect\sectd c}}"), &[numbers], &["saftn"]);
    let numbers = r"\saftnstart2\saftnrestart\saftnnzodiacd";
    has(&format!(r"{{\rtf1\aftnnar\sectd{numbers} a\chftn{{\footnote\ftnalt b}}}}"), &[numbers], &[]);
    // Of notes that are not there, and what is so in every document.
    let usual = r"\sftnbj\sftnstart1\sftnrstcont\sftnnar";
    has(&format!(r"{{\rtf1\sectd{usual}\saftnnalc a{note}}}"), &[], &["sftn", "saftn"]);
    has(r"{\rtf1\sectd\sftnnalc a}", &[], &["sftn"]);
    // It says something if the document has it otherwise.
    has(&format!(r"{{\rtf1\ftnnruc\sectd{usual} a{note}}}"), &[r"\ftnnruc", r"\sftnnar"], &[]);
    has(&format!(r"{{\rtf1\ftnndbnumk a{note}}}"), &[r"\ftnndbnumk"], &[]);
    // Then a typed number may not be the one that the note would have.
    let typed = again(r"{\rtf1\sectd\sftnnalc a{\super 1{\footnote{\super 1} b}}}");
    assert!(!typed.contains(r"\chftn"), "{typed}");
}

/// Word names a font for Latin letters and one for those of East Asia.
#[test]
fn text_with_two_fonts() {
    let fonts = r"{\fonttbl{\f0 Times;}{\f1\fcharset128 Mincho;}}";
    let text = r"\loch\af0\hich\af0\dbch\f1 a\'88\'c0{\hich\af0\dbch\af1\loch\f0 b}{\f1 c}\par\par";
    let document = read(&format!(r"{{\rtf1\deff1{fonts}{text}}}"));
    let blocks = &document.sections[0].blocks;
    let [Block::Paragraph(p), Block::Paragraph(empty)] = &blocks[..] else { panic!("{blocks:?}") };
    // The default font is the other one. The two bytes are decoded with the font that they are of.
    let runs: Vec<_> = p.inlines.iter().map(|inline| (&inline.kind, inline.props.font.as_deref())).collect();
    let text = |text: &str| InlineKind::Text(text.into());
    assert_eq!(runs, [(&text("a\u{5b89}"), None), (&text("b"), Some("Times")), (&text("c"), None)]);
    assert_eq!(empty.mark.font.as_deref(), Some("Times"));
    let document = read(&format!(r"{{\rtf1\deff1{fonts}\loch\af0\dbch\af1 a}}"));
    let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
    assert_eq!(p.inlines[0].props.font.as_deref(), Some("Times"));
}

/// A style that has the default font says nothing of it.
#[test]
fn the_font_of_a_style() {
    let fonts = r"{\fonttbl{\f0 Times;}{\f1 Arial;}}";
    let styles = r"{\stylesheet{\s0 a;}{\s1\f1\sbasedon0 b;}{\s2\sbasedon1 c;}}";
    let written = again(&format!(r"{{\rtf1\deff0{fonts}{styles}\pard\plain\s2 d}}"));
    for words in [r"{\s1\fs24", r"{\s2\f1", r"{\s3\f0"] {
        assert!(written.contains(words), "{written}");
    }
}

#[test]
fn lines_around_a_paragraph() {
    let colors = r"{\colortbl;\red255\green0\blue0;\red0\green0\blue255;}";
    let lines =
        r"\brdrt\brdrs\brdrw15\brdrcf2\brsp20\brdrl\brdrnone\brdrb\brdrdb\brdrw10\brdrcf0\cbpat1\shading0";
    let rtf = format!(r"{{\rtf1{colors}{{\stylesheet{{\s1\box\brdrs a;}}}}\pard{lines} b\par\pard c\par}}");
    let words = [r"\brdrt\brdrs\brdrw15\brdrcf1\brsp20\brdrb\brdrdb\brdrw10\cbpat2", r"\box\brdrs"];
    has(&rtf, &words, &[r"\brdrl", "brdrnone", "shading"]);
    let document = read(&rtf);
    let own = |i: usize| match &document.sections[0].blocks[i] {
        Block::Paragraph(p) => p.own.iter().map(|own| String::from_utf8_lossy(&own.data)).collect(),
        Block::Table(_) => vec![],
    };
    assert_eq!(own(0), ["brdrt brdrs brdrw15 brdrcf255 brsp20 brdrb brdrdb brdrw10", "cbpat16711680"]);
    assert!(own(1).is_empty());
}

/// LibreOffice says in a style only what differs from the one it is based on, and nothing of the rest in the text.
#[test]
fn lines_of_the_style_below() {
    let line = r"\box\brdrs\brdrw20\brsp60\cbpat1";
    let none = r"\brdrt\brdrnone\brdrl\brdrnone\brdrb\brdrnone\brdrr\brdrnone";
    let file = |generator: &str| {
        let sheet = format!(
            r"{{\stylesheet{{\s3\sbasedon2\i Grand;}}{{\s1{line}\hyphpar0 Base;}}{{\s2\sbasedon1\b Child;}}{{\s4\sbasedon1{none}\hyphpar1 Bare;}}}}"
        );
        let text = format!(
            r"\pard\plain\s1{line} a\par\pard\plain\s2\b b\par\pard\plain\s3\b\i c\par\pard\plain\s4{none}\hyphpar1 d\par\pard\plain\s2\b{none}\cbpat2 e\par\pard\plain\s1 f\par"
        );
        let colors = r"{\colortbl;\red255\green0\blue0;\red0\green255\blue0;}";
        read(&format!(r"{{\rtf1{colors}{sheet}{{\*\generator {generator};}}\hyphauto1{text}}}"))
    };
    let own = |own: &[Own]| {
        let mut own: Vec<_> = own
            .iter()
            .map(|own| (own.key.to_string(), String::from_utf8_lossy(&own.data).into_owned()))
            .collect();
        own.sort();
        own.into_iter().map(|(key, data)| format!("{key}: {data}")).collect::<Vec<_>>()
    };
    let paragraphs = |document: &Document| -> Vec<Vec<String>> {
        let one = |block: &Block| if let Block::Paragraph(p) = block { own(&p.own) } else { vec![] };
        document.sections[0].blocks.iter().map(one).collect()
    };
    let lines = "borders: box brdrs brdrw20 brsp60";
    let [red, green] = ["shading: cbpat16711680", "shading: cbpat65280"];
    let all = [lines, "hyphens: hyphpar0", red];
    let document = file("LibreOffice/26.2");
    let styles: Vec<_> = document.styles.iter().map(|style| (&style.name[..], own(&style.own))).collect();
    let expected: [(&str, &[&str]); 4] = [("Grand", &all), ("Base", &all), ("Child", &all), ("Bare", &[red])];
    assert_eq!(styles, expected.map(|(name, own)| (name, own.iter().map(|&s| s.to_owned()).collect())));
    // What a style says itself is said again in the text, or does not hold there.
    let expected: [&[&str]; 6] = [&[lines, red], &all, &all, &[red], &["hyphens: hyphpar0", green], &[]];
    assert_eq!(
        paragraphs(&document),
        expected.map(|own| own.iter().map(|&s| s.to_owned()).collect::<Vec<_>>())
    );
    // It takes over what is not said, so it is said that there is none.
    let bytes = save(&document, &Limits::default()).unwrap().0;
    let written = String::from_utf8(bytes).unwrap();
    assert!(written.contains(&format!(r"{{\s4{none}\hyphpar1\cbpat")), "{written}");
    assert!(written.contains(&format!(r"\pard\plain\s2{none}\hyphpar1\fs24{{")), "{written}");
    // Others say everything everywhere.
    let document = file("Riched20 10.0");
    assert_eq!(own(&document.styles[2].own), Vec::<String>::new());
    assert_eq!(paragraphs(&document)[1], Vec::<String>::new());
}

/// What each paragraph has may take as much memory to write as it took to read, not many times more.
#[test]
fn many_paragraphs_with_lines() {
    let line = |edge: char| format!(r"\brdr{edge}\brdrs\brdrw10\brsp20\brdrcf1");
    let lines: String = "tblr".chars().map(line).collect();
    let text = format!(r"\pard{lines}\shading2000\cbpat1\posx100\posy200\absw3000 text\par").repeat(2000);
    let limits = Limits { memory: 20 << 20, ..Limits::default() };
    let rtf = format!(r"{{\rtf1{{\colortbl;\red255\green0\blue0;}}{text}}}");
    let document = open(rtf.as_bytes(), &limits).unwrap().0;
    let written = save(&document, &limits).unwrap().0;
    assert_eq!(open(&written, &limits).unwrap().0, document);
}

#[test]
fn cells_with_thick_lines_and_padding() {
    let rtf = r"{\rtf1\trowd\trgaph100\trpaddl50\trpaddfl3\clbrdrt\brdrth\brdrw15\clbrdrb\brdrw15\brdrth\clbrdrl\brdrw15\brdrs\cellx1000\pard\intbl a\cell\row\pard\brdrt\brdrs b}";
    let lines = r"\clbrdrt\brdrs\brdrw30\clbrdrl\brdrs\brdrw15\clbrdrb\brdrs\brdrw30\cellx1000";
    has(rtf, &[r"\trgaph50", lines], &[]);
    has(r"{\rtf1\trowd\trgaph100\trpaddl50\cellx1000\pard\intbl a\cell\row}", &[r"\trgaph100"], &[]);
}

/// Without `\chftn` the mark of a note is the text before it.
#[test]
fn notes_with_a_typed_mark() {
    let rtf = r"{\rtf1 a{\super 1{\footnote{\super 1} b\par}} c2{\footnote\tab  2}{\super *{\footnote * d}}}";
    let document = read(rtf);
    let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
    let kinds: Vec<_> = p.inlines.iter().map(|inline| (&inline.kind, inline.own.len())).collect();
    let text = |text: &str| InlineKind::Text(text.into());
    let note = |n| InlineKind::Note(NoteId(n));
    // The first two are the numbers that the notes have anyway.
    let expected =
        [(&text("a"), 0), (&note(0), 0), (&text(" c"), 0), (&note(1), 0), (&text("*"), 0), (&note(2), 1)];
    assert_eq!(kinds, expected);
    assert_eq!(p.inlines[1].props.position, Some(Position::Super));
    let inside = |n: usize| match &document.notes[n].blocks[0] {
        Block::Paragraph(p) => p.inlines.iter().map(|inline| inline.kind.clone()).collect::<Vec<_>>(),
        Block::Table(_) => vec![],
    };
    let number = InlineKind::NoteNumber;
    assert_eq!(
        [inside(0), inside(1), inside(2)],
        [vec![number.clone(), text(" b")], vec![InlineKind::Tab, text(" "), number], vec![text("* d")]]
    );
    // In one group: otherwise LibreOffice gives the note a number as well.
    has(rtf, &[r"{\plain\fs24\super*{\footnote"], &[]);
    // And only the mark: it takes all raised text there as that, and shows it before the note.
    for (text, written) in [
        (r"{\super 7, }{\super 8{\footnote{\super 8} d}}", r"\super 7, }{\plain\fs24\super 8{\footnote"),
        (r"{\super 2}{\super *{\footnote * d}}", r"\super 2}{\plain\fs24\super*{\footnote"),
        (r"{\super 2, }{\super *{\footnote d}}", r"\super 2, }{\plain\fs24\super*{\footnote"),
        (r"{\super , {\footnote d}}", r"{\plain\fs24\super, {\footnote"),
    ] {
        has(&format!(r"{{\rtf1 {text}}}"), &[written], &[]);
    }
    // Not if they do not look the same.
    has(r"{\rtf1 {\super *}{\footnote * d}}", &[r"\super*}{\plain\fs24{\footnote"], &[]);
    // Not the number that it would have, or part of another.
    for rtf in [r"{\rtf1 a2{\footnote 2}}", r"{\rtf1 11{\footnote 1}}", r"{\rtf1\ftnrestart 1{\footnote 1}}"]
    {
        assert!(!again(rtf).contains(r"\chftn"));
    }
    // Programs count only the notes that have a number, so 3 is not the number of the third here, and 2 is.
    let two = r"a{\super 1{\footnote{\super 1} b}}{\super 2{\footnote no number}}";
    for (n, count) in [(3, 2), (2, 4)] {
        let written = again(&format!(r"{{\rtf1 {two}c{{\super {n}{{\footnote{{\super {n}}} d}}}}}}"));
        assert_eq!(written.matches(r"\chftn").count(), count, "{written}");
    }
}

/// What the text says that a formula of Word 2007 becomes.
fn formula(rtf: &str) -> String {
    let (document, losses) =
        open(format!(r"{{\rtf1 {{\*\moMath {rtf}}}}}").as_bytes(), &Limits::default()).unwrap();
    assert!(losses.iter().any(|loss| (loss.what, loss.how) == (What::Object, How::Approximated)));
    assert_eq!(losses.iter().count(), 1, "{losses:?}");
    let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
    match &p.inlines[..] {
        [] => String::new(),
        [Inline { kind: InlineKind::Text(text), .. }] => text.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn formulas_are_text() {
    let run = |text: &str| format!(r"{{\mr\mscr0\msty2 {text}}}");
    let part = |name: &str, text: &str| format!(r"{{\m{name} {}}}", run(text));
    let object = |name: &str, said: &str, parts: &[(&str, &str)]| {
        let parts: String = parts.iter().map(|(name, text)| part(name, text)).collect();
        format!(r"{{\m{name}{{\m{name}Pr {said}{{\mctrlPr\f1 no}}}}{parts}}}")
    };
    for (said, name, parts, text) in [
        ("", "f", &[("num", "a"), ("den", "b")][..], "a/b"),
        (r"{\mtype skw}", "f", &[("num", "a+b"), ("den", "10")], "(a+b)/10"),
        (r"{\mtype nobar}", "f", &[("num", "n"), ("den", "k")], "n¦k"),
        ("", "sSup", &[("e", "x"), ("sup", "2")], "x^2"),
        ("", "sSub", &[("e", "x"), ("sub", "i+1")], "x_(i+1)"),
        ("", "sSubSup", &[("e", "(a)(b)"), ("sub", "1"), ("sup", "2")], "((a)(b))_1^2"),
        ("", "sPre", &[("sub", "1"), ("sup", "2"), ("e", "H")], "_1^2 H"),
        (r"{\mdegHide on}", "rad", &[("deg", ""), ("e", "x+1")], "√(x+1)"),
        ("", "rad", &[("deg", "3"), ("e", "x")], "∛x"),
        ("", "rad", &[("deg", "n"), ("e", "x")], "√[n]x"),
        (r"{\mchr \u8721?}", "nary", &[("sub", "i=1"), ("sup", "n"), ("e", "i")], "∑_(i=1)^n i"),
        (r"{\msubHide on}{\msupHide on}", "nary", &[("sub", "a"), ("sup", ""), ("e", "x")], "∫ x"),
        ("", "d", &[("e", "a"), ("e", "b")], "(a|b)"),
        (r"{\mbegChr [}{\mendChr ]}{\msepChr ;}{\mgrow on}", "d", &[("e", "a"), ("e", "b")], "[a;b]"),
        (r"{\mbegChr \{}{\mendChr }", "d", &[("e", "a")], "{a"),
        ("", "func", &[("fName", "sin"), ("e", "x")], "sin x"),
        ("", "func", &[("fName", "sin"), ("e", "x+y")], "sin(x+y)"),
        ("", "limLow", &[("lim", "n"), ("e", "x")], "x_n"),
        ("", "limUpp", &[("lim", "n"), ("e", "x")], "x^n"),
        ("", "limLow", &[("lim", r"n\u8594?0"), ("e", "lim")], "lim_(n→0)"),
        ("", "func", &[("fName", "lim"), ("e", "")], "lim"),
        ("", "acc", &[("e", "x")], "x\u{302}"),
        (r"{\mpos top}", "bar", &[("e", "x")], "x\u{305}"),
        ("", "eqArr", &[("e", "a=1"), ("e", "b=2")], "a=1; b=2"),
        (r"{\mshow off}", "phant", &[("e", "x")], ""),
        (r"{\mopEmu on}", "box", &[("e", "x=")], "x="),
    ] {
        assert_eq!(formula(&object(name, said, parts)), text);
    }
    // One in another, a matrix, and text that stands in no run.
    let inner = object("sSup", "", &[("e", "x"), ("sup", "2")]);
    assert_eq!(formula(&format!(r"y={{\mf{{\mnum {inner}}}{{\mden 2}}}}{}", run("+1"))), "y=(x^2)/2+1");
    let row = |a, b| format!(r"{{\mmr{}{}}}", part("e", a), part("e", b));
    let matrix = format!(r"{{\mm{{\mmPr{{\mmcs{{\mmc no}}}}}}{}{}}}", row("a", "b"), row("c", "d"));
    assert_eq!(formula(&matrix), "a, b; c, d");
    assert_eq!(formula(&matrix.replace("mmr", "mr")), "a, b; c, d");
}

/// Each run of a formula says for itself whether it was taken out or is hidden, but the text of it all is one piece.
#[test]
fn formulas_with_parts_that_are_not_shown() {
    let object = (What::Object, How::Approximated);
    let deleted = (What::Revision, How::Dropped);
    let half = r"{\mf{\mnum{\mr\deleted a}}{\mden{\mr b}}}";
    let gone =
        r"{\mr x}{\mf{\mfPr\deleted{\mtype skw}}{\mnum{\mr\deleted a}}{\mden{\md{\me{\mr\deleted b}}}}}";
    for (formula, texts, is_hidden, losses) in [
        (r"{\mr\deleted a}{\mr b}", "b", false, &[object, deleted][..]),
        (r"{\mr c}{\mr\deleted d}", "c", false, &[object, deleted]),
        (r"{\mr\v a}{\mr b}", "ab", false, &[object]),
        (r"{\mr a}{\mr\v b}", "ab", false, &[object]),
        (r"{\mr\v a} {\mr\v b}", "a b", true, &[object]),
        (half, "/b", false, &[object, deleted]),
        (gone, "x", false, &[object, deleted]),
    ] {
        let rtf = format!(r"{{\rtf1{{\*\moMath{formula}}}}}");
        let document = read(&rtf);
        let Block::Paragraph(paragraph) = &document.sections[0].blocks[0] else { panic!() };
        let [Inline { kind: InlineKind::Text(text), props, .. }] = &paragraph.inlines[..] else {
            panic!("{rtf}")
        };
        assert_eq!((text.as_str(), props.hidden == Some(true)), (texts, is_hidden), "{rtf}");
        assert_eq!(told(&rtf), losses, "{rtf}");
    }
    // No line is left of one that is gone.
    let lines = r"{\rtf1{\*\moMathPara{\*\moMath{\mr\deleted a}}{\*\moMath{\mr b}}{\*\moMath{\mr c}}}}";
    let document = read(lines);
    let Block::Paragraph(paragraph) = &document.sections[0].blocks[0] else { panic!() };
    assert_eq!(paragraph.inlines.len(), 3);
    assert_eq!(paragraph.inlines[1].kind, InlineKind::LineBreak);
}

/// Neither text nor digits of it may run into the formula.
#[test]
fn formulas_with_something_else_in_them() {
    let picture = r"{\*\shppict{\pict\pngblip 89504e47}}{\nonshppict{\pict\wmetafile8 0102}}";
    for (inside, what) in [
        (r"{\pict\pngblip 89504e47}", What::Picture),
        (picture, What::Picture),
        (r"{\object\objemb{\*\objdata 00}{\result{b}}}", What::Object),
        (r"{\shp{\*\shpinst{\shptxt b\par}}{\shprslt b}}", What::Object),
        (r"{\*\do\dobxcolumn{\dptxbxtext b}}", What::Object),
        (r"{\super\chftn{\footnote{\super\chftn} b}}", What::Note),
        (r"{\header b\par}", What::Section),
        (r"{\footerf b\par}", What::Section),
        (r"{\field{\*\fldinst PAGE}{\fldrslt 1}}", What::Field),
    ] {
        let formula = format!(r"{{\*\moMath{{\mr x{inside}}}{{\mf{{\mnum 1}}{{\mden 2{inside}}}}}}}");
        let rtf = format!(r"{{\rtf1 a{formula} b}}");
        let document = read(&rtf);
        let Block::Paragraph(paragraph) = &document.sections[0].blocks[0] else { panic!() };
        assert!(
            matches!(&paragraph.inlines[..], [Inline { kind: InlineKind::Text(text), .. }] if text == "ax1/2 b"),
            "{rtf}"
        );
        assert_eq!((document.sections[0].blocks.len(), document.notes.len()), (1, 0));
        assert!(document.sections[0].headers == Bands::default() && document.pictures.is_empty());
        assert!(told(&rtf).contains(&(what, How::Dropped)), "{rtf}: {:?}", told(&rtf));
    }
}

/// A sign is one character, whatever the file says, and a group is one thing.
#[test]
fn formulas_that_are_damaged() {
    let between = format!(r"{{\md{{\mdPr{{\msepChr {}}}}}{{\me a}}{{\me b}}}}", r"\'e9x".repeat(500));
    assert_eq!(formula(&between), "(aéxéxb)");
    for (rtf, texts) in [
        (r"{\*\moMath{\mf\mnum a}}{\*\moMath{\mr b}}{\*\moMath{\mr c}}", "a/bc"),
        (r"{\*\moMath\mf{\mnum a}{\mden b}}{\*\moMath{\mr c}}", "abc"),
    ] {
        let rtf = format!(r"{{\rtf1{rtf}}}");
        let Block::Paragraph(paragraph) = &read(&rtf).sections[0].blocks[0] else { panic!() };
        assert!(
            matches!(&paragraph.inlines[..], [Inline { kind: InlineKind::Text(text), .. }] if text == texts)
        );
        assert!(told(&rtf).contains(&(What::Damage, How::Approximated)), "{rtf}");
    }
}

#[test]
fn formulas_in_the_text() {
    let one = |text: &str| format!(r"{{\*\moMath{{\mr\f1\i {text}}}}}");
    let picture = r"{\mmathPict{\*\shppict{\pict\pngblip 89504e47}}{\nonshppict{\pict\wmetafile8 01}}}";
    let fonts = r"{\fonttbl{\f0 Times;}{\f1 Cambria Math;}}{\*\mmathPr\mmathFont1}";
    let paragraph = r"{\*\moMathPara{\moMathParaPr\mjc1}";
    let rtf = format!(
        r"{{\rtf1\deff0{fonts}a {{\mmath{}{picture}}} b\par{{\mmath{paragraph}{}{}}}{picture}}}}}",
        one("x"),
        one("y"),
        one("z")
    );
    let document = read(&rtf);
    let runs = |n: usize| match &document.sections[0].blocks[n] {
        Block::Paragraph(p) => {
            p.inlines.iter().map(|inline| (inline.kind.clone(), inline.props.font.as_deref())).collect()
        }
        Block::Table(_) => vec![],
    };
    let text = |text: &str| InlineKind::Text(text.into());
    let math = Some("Cambria Math");
    assert_eq!(runs(0), [(text("a "), None), (text("x"), math), (text(" b"), None)]);
    assert_eq!(runs(1), [(text("y"), math), (InlineKind::LineBreak, None), (text("z"), math)]);
    assert!(document.pictures.is_empty());
    again(&rtf);
}
