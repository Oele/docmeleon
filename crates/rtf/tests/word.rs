//! What files by Word have that changes where text stands, one thing at a time. All of it is made by hand.

use docmeleon_core::{Budget, Color, How, Length, Limits, Rgb, Unit, What};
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

/// RTF says apart whether a text is superscript and how far it is raised.
#[test]
fn raised_characters() {
    let position = |rtf: &str| {
        let document = read(&format!(r"{{\rtf1 {rtf} a}}"));
        let [Block::Paragraph(p)] = &document.sections[0].blocks[..] else { panic!("{rtf}") };
        p.inlines[0].props.position
    };
    let raised = |n| Some(Position::Raised(Length::new(n, Unit::HALF_POINT)));
    for (rtf, expected) in [
        (r"\super\up0", Some(Position::Super)),
        (r"\dn0\sub", Some(Position::Sub)),
        (r"\super\dn0\nosupersub", None),
        (r"\up8\nosupersub", raised(8)),
        (r"\super\up8", Some(Position::Super)),
        (r"\dn8\sub", Some(Position::Sub)),
        (r"\super\up8\nosupersub", raised(8)),
        (r"\up8\up0", None),
        (r"\super\plain", None),
    ] {
        assert_eq!(position(rtf), expected, "{rtf}");
    }
    let styles = r"{\rtf1{\stylesheet{\s0 Normal;}{\s1\up8 one;}{\s2\super two;}}";
    has(
        &format!(r"{styles}\pard\plain\s1 {{\plain\s1\super a}}{{\plain\s1\up0 b}}\par}}"),
        &[r"\up0\super a", r"\up0\nosupersub b"],
        &[],
    );
    has(
        &format!(r"{styles}\pard\plain\s2 {{\plain\s2\up8 a}}{{\plain\s2\nosupersub b}}\par}}"),
        &[r"\nosupersub\up8 a", r"\nosupersub b"],
        &[],
    );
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
    has(r"{\rtf1\htmautsp\noxlattoyen0 a}", &[r"\htmautsp"], &["noxlattoyen"]);
    has(r"{\rtf1\htmautsp a  b}", &[r"\htmautsp"], &[r"\dntblnsbdb"]);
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

#[test]
fn what_is_known_of_fonts() {
    let fonts = r"{\fonttbl{\f0\froman\fprq2 Times;}{\f1\fscript\fcharset0\fprq1{\*\panose 0}{\*\falt Courier New;}Mine;}{\f2\fnil Its;}}";
    let text = format!(r"{{\rtf1\deff0{fonts} a\f1 b\f2 c}}");
    let mine = r"{\f2\fscript\fcharset0\fprq1{\*\falt Courier New}Mine;}";
    has(&text, &[r"{\f0\froman\fcharset0\fprq2 Times;}", mine, r"{\f1\fnil\fcharset0 Its;}"], &[]);
    let other = Some("Courier New".into());
    let mine = Font { name: "Mine".into(), family: FontFamily::Script, is_fixed: Some(true), other };
    assert_eq!(read(&text).fonts, [mine]);
}

/// The font of spaces that are wider is that of letters of East Asia.
#[test]
fn the_default_font_for_east_asia() {
    let fonts = r"{\fonttbl{\f0 Times;}{\f1 Arial;}{\f2 Times;}}";
    has(&format!(r"{{\rtf1\deff0\stshfdbch2{fonts}a  b}}"), &[r"\deff0\stshfdbch0"], &[r"\dntblnsbdb"]);
    let other = [r"\deff0\stshfdbch1", r"{\f1\fswiss\fcharset0\fprq2 Arial;}"];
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
            Block::Paragraph(p) => p.typed_label().iter().chain(&p.inlines).map(text).collect(),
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

/// Where a frame is that is as wide as its text, its line is.
#[test]
fn a_frame_as_wide_as_its_text_says_where_lines_are() {
    let (center, right) = (Some(Alignment::Center), Some(Alignment::Right));
    for (said, wanted) in [
        (r"\pvpara\phmrg\posxc\posy0", center),
        (r"\ql\phmrg\posxr", right),
        (r"\phmrg\posxo\qj", right),
        (r"\phmrg\posxr\absw0", right),
        (r"\rtlpar\qr\posxc", center),
        // It says itself where its lines are.
        (r"\qc\posxr", center),
        // A frame with a width of its own has room beside the line, and a table is in a frame as a whole.
        (r"\posxr\absw500", None),
        (r"\posx500", None),
        (r"\posxl", None),
        (r"\intbl\posxr", None),
        (r"\dropcapli3\dropcapt1\posxc", None),
    ] {
        let document = read(&format!(r"{{\rtf1{{\footer\pard{said} 7\par}}b}}"));
        let Some([Block::Paragraph(number), ..]) = document.sections[0].footers.other.as_deref() else {
            assert!(said.contains("intbl"));
            continue;
        };
        assert_eq!(number.props.alignment, wanted, "{said}");
    }
    // RTF has the frame still.
    has(r"{\rtf1\pard\phmrg\posxr 7\par b}", &[r"\qr", r"\phmrg\posxr"], &[]);
}

#[test]
fn room_that_the_program_decides_on() {
    let rtf = r"{\rtf1\pard\sb100\sa100\sbauto1\saauto1 a\par\pard\sb100\sbauto0 b\par}";
    has(rtf, &[r"\sb100\sa200\sbauto1\saauto1"], &[]);
    let mut document = read(rtf);
    let Block::Paragraph(p) = &mut document.sections[0].blocks[0] else { panic!() };
    assert_eq!((p.props.above, p.props.below), (Some(Length::points(5)), Some(Length::points(10))));
    // If the room is another now, that holds.
    p.props.above = Some(Length::twips(300));
    let written = String::from_utf8(save(&document, &Limits::default()).unwrap().0).unwrap();
    assert!(written.contains(r"\sb300\sa200\saauto1"), "{written}");
    // Where paragraphs share it, there is more, but none above the first.
    let rtf =
        r"{\rtf1\htmautsp\pard\sb100\sa100\sbauto1\saauto1 a\par\pard\sb100\sa100\sbauto1\saauto1 b\par}";
    has(rtf, &[r"\pard\plain\sa280\sbauto1\saauto1", r"\sb280\sa280\sbauto1\saauto1"], &[]);
}

#[test]
fn pages_and_lines_of_a_section() {
    let rtf = r"{\rtf1\pgnlcrm\linemod5\linex300\vertalc\sectlinegrid360 a\sect\sectd\linex0\cols2\colno1\colw100\colsr50\colno2\colw200 b\sect\sectd c}";
    let mut document = read(rtf);
    let keys: Vec<Vec<_>> =
        document.sections.iter().map(|section| section.own.iter().map(|own| own.key).collect()).collect();
    assert_eq!(keys, [vec!["section"], vec![], vec![]]);
    let first = &document.sections[0];
    assert_eq!((first.page_numbers, first.align), (NumberKind::LowerRoman, VerticalAlign::Middle));
    let words = [r"\pgnlcrm\vertalc\linemod5\linex300", r"\colno1\colw100\colsr50\colno2\colw200"];
    has(rtf, &words, &["linegrid"]);
    let [one, two] = &document.sections[1].columns.uneven[..] else { panic!() };
    assert_eq!([one.width, one.gap, two.width, two.gap], [100, 50, 200, 0].map(Length::twips));
    // This is no way to say it.
    document.sections[1].columns.count = 3;
    let (written, lost) = save(&document, &Limits::default()).unwrap();
    let written = String::from_utf8(written).unwrap();
    assert!(written.contains(r"\cols3") && !written.contains(r"\colno"), "{written}");
    assert_eq!(
        lost.iter().map(|loss| (loss.what, loss.how)).collect::<Vec<_>>(),
        [(What::Section, How::Approximated)]
    );
}

/// Of what the model has too, that holds. The rest is kept as it is.
#[test]
fn kinds_of_page_numbers_and_places_of_text() {
    let section = |words: &str| read(&format!(r"{{\rtf1\sectd{words} a}}")).sections.remove(0);
    for (words, kind, align, own) in [
        (r"\pgnid\vertalb", NumberKind::Dashes, VerticalAlign::Bottom, ""),
        (r"\pgndecd\pgnucltr\vertalj\vertal", NumberKind::UpperLetter, VerticalAlign::Bottom, ""),
        (r"\pgnucltr\pgndecd\vertalc\vertalj", NumberKind::Decimal, VerticalAlign::Top, "pgndecd vertalj"),
        (r"\pgndec\vertalt", NumberKind::Decimal, VerticalAlign::Top, ""),
    ] {
        let section = section(words);
        assert_eq!((section.page_numbers, section.align), (kind, align), "{words}");
        let said: Vec<_> = section.own.iter().map(|own| String::from_utf8_lossy(&own.data)).collect();
        assert_eq!(said.concat(), own);
    }
    let mut document = read(r"{\rtf1\sectd\pgndecd\vertalj a}");
    let section = &mut document.sections[0];
    (section.page_numbers, section.align) = (NumberKind::UpperRoman, VerticalAlign::Middle);
    let written = String::from_utf8(save(&document, &Limits::default()).unwrap().0).unwrap();
    assert!(written.contains(r"\pgnucrm\vertalc") && !written.contains("pgndecd"), "{written}");
    document.sections[0].page_numbers = NumberKind::Words;
    assert!(!save(&document, &Limits::default()).unwrap().1.is_empty());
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
    has(r"{\rtf1\enddoc\aftnnar a}", &[r"\ftnbj\aenddoc"], &["aftnnar"]);
    has(r"{\rtf1\enddoc\aftnnar a\chftn{\footnote b}}", &[r"\aenddoc", r"\enddoc"], &[r"\ftnbj", "aftnnar"]);
    has(
        r"{\rtf1\aendnotes\aftnnar a\chftn{\footnote\ftnalt b}}",
        &[r"\aftnnar\ftnbj\aendnotes"],
        &["aenddoc"],
    );
}

#[test]
fn numbers_of_notes() {
    let rtf = r"{\rtf1\ftnstart3\ftnrstpg\ftnnchi\aftnstart2\aftnrestart\aftnnauc a\chftn{\footnote b}}";
    let document = read(rtf);
    let numbers = |kind, start, again| NoteNumbers { kind, start, again };
    assert_eq!(document.footnotes, numbers(NumberKind::Signs, 3, NumbersAgain::Page));
    assert_eq!(document.endnotes, numbers(NumberKind::UpperLetter, 2, NumbersAgain::Section));
    has(rtf, &[r"\ftnstart3\ftnrstpg\ftnnchi\aftnstart2\aftnrestart\aftnnauc"], &[]);
    // Endnotes of which nothing is said have small Roman numbers.
    let kind = |words: &str| read(&format!(r"{{\rtf1{words} a\chftn{{\footnote\ftnalt b}}}}")).endnotes.kind;
    assert_eq!([kind(""), kind(r"\aftnnar")], [NumberKind::LowerRoman, NumberKind::Decimal]);
    assert_eq!(read(r"{\rtf1 a\chftn{\footnote b}}").endnotes, NoteNumbers::default());
    has(r"{\rtf1 a\chftn{\footnote\ftnalt b}}", &[r"\aftnnrlc"], &[]);
    // The model does not have this kind.
    let mut document = read(r"{\rtf1\aftnndbar a\chftn{\footnote\ftnalt b}}");
    assert_eq!(document.endnotes.kind, NumberKind::Decimal);
    let written = |document: &Document| {
        let (bytes, losses) = save(document, &Limits::default()).unwrap();
        (String::from_utf8(bytes).unwrap(), losses.is_empty())
    };
    assert!(written(&document).0.contains(r"\aftnndbar"));
    document.endnotes.kind = NumberKind::LowerLetter;
    let (text, is_all) = written(&document);
    assert!(text.contains(r"\aftnnalc") && !text.contains("aftnndbar") && is_all, "{text}");
    document.endnotes.kind = NumberKind::Words;
    assert!(!written(&document).1);
}

#[test]
fn places_with_names() {
    let name = |inline: &Inline| match &inline.kind {
        InlineKind::Bookmark(Bookmark::Start(name)) => format!("({name}"),
        InlineKind::Bookmark(Bookmark::End(name)) => format!("{name})"),
        InlineKind::Text(text) => text.clone(),
        _ => "?".to_owned(),
    };
    let start = |name: &str| format!(r"{{\*\bkmkstart {name}}}");
    let end = |name: &str| format!(r"{{\*\bkmkend {name}}}");
    for (rtf, expected) in [
        (format!("a{}b{}c", start("x y"), end("x y")), &["a(x yb"][..]),
        // One can go on in another paragraph. Behind the last there is none.
        (format!(r"{}a\par b\par{}", start(r"\u233?"), end(r"\'e9")), &["(éa", "bé)"]),
        (format!(r"a\par{}\par{}b", start("x"), end("x")), &["a", "(x", "x)b"]),
        // Between the end of a cell and that of a row there is no paragraph.
        (format!(r"\trowd\cellx9\intbl{}a\cell{}\row\pard b\par", start("x"), end("x")), &["x)b"]),
        // In the instruction of a field, and before the number of a note.
        (format!(r"a{{\field{{\*\fldinst{} FORMTEXT}}{{\fldrslt c}}}}{}", start("x"), end("x")), &["a(x?x)"]),
        (format!(r"a{}\sect{}", start("x"), end("x")), &["a(xx)"]),
        (format!("a{}b", start("")), &["ab"]),
    ] {
        let rtf = format!(r"{{\rtf1 {rtf}}}");
        let document = read(&rtf);
        assert!(told(&rtf).is_empty());
        let paragraphs = document.sections[0].blocks.iter().filter_map(|block| match block {
            Block::Paragraph(p) => Some(p.inlines.iter().map(name).collect::<String>()),
            Block::Table(_) => None,
        });
        let now: Vec<String> = paragraphs.collect();
        let expected: Vec<&str> =
            expected.iter().map(|&s| if s == "a(x yb" { "a(x ybx y)c" } else { s }).collect();
        assert_eq!(now, expected, "{rtf}");
        again(&rtf);
    }
}

/// Word keeps it with the properties of the drawing that it makes of a picture.
#[test]
fn what_is_to_be_seen_in_a_picture() {
    let prop = |name: &str, value: &str| format!(r"{{\sp{{\sn {name}}}{{\sv {value}}}}}");
    let props =
        [prop("shapeType", "75"), prop("wzDescription", r"A \'e9\u8364?"), prop("fLine", "0")].concat();
    let rtf =
        format!(r"{{\rtf1 a{{\pict{{\*\picprop\shplid1{props}}}\pngblip\picwgoal200\pichgoal100 00ff}}}}");
    let document = read(&rtf);
    let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
    let InlineKind::Picture(placed) = &p.inlines[1].kind else { panic!() };
    assert_eq!(placed.description.as_deref(), Some("A é€"));
    assert_eq!(&document.pictures[0].data[..], [0, 0xff]);
    has(&rtf, &[r"{\pict{\*\picprop{\sp{\sn wzDescription}{\sv A \'e9\'80}}}\pngblip"], &["shapeType"]);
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
    let edges = ["brdrt", "brdrl", "brdrb", "brdrr"];
    let words = [
        r"\brdrt\brdrs\brdrw15\brdrcf1\brsp20\brdrb\brdrdb\brdrw10\cbpat2",
        &edges.map(|edge| format!(r"\{edge}\brdrs\brdrw15")).concat(),
    ];
    has(&rtf, &words, &["brdrnone", "shading"]);
    let document = read(&rtf);
    let own = |i: usize| match &document.sections[0].blocks[i] {
        Block::Paragraph(p) => (&p.props, &p.own),
        Block::Table(_) => panic!(),
    };
    let [red, blue] = [[255, 0, 0], [0, 0, 255]].map(|color| Color::Rgb(Rgb::from_bytes(color)));
    let line = |kind, width, color| Some(Border { kind, width: Length::twips(width), color });
    let sides = Sides {
        top: line(BorderKind::Single, 15, blue),
        bottom: line(BorderKind::Double, 10, Color::Auto),
        ..Sides::default()
    };
    let room = Sides { top: Length::twips(20), ..Sides::default() };
    assert_eq!(own(0).0.borders, Some(Borders { sides, between: None, room }));
    assert_eq!(own(0).0.background, Some(red));
    assert_eq!((own(1).0.borders, own(1).0.background), (None, None));
    assert!(own(0).1.is_empty() && own(1).1.is_empty());
    // A style can have them, and a paragraph in it none.
    let rtf = r"{\rtf1{\stylesheet{\s1\box\brdrs\cbpat1 a;}}\pard\s1\par}";
    let none = r"\brdrt\brdrnone\brdrl\brdrnone\brdrb\brdrnone\brdrr\brdrnone";
    has(rtf, &[none], &["cbpat"]);
}

/// What the model has is as near as it can be, and the file gets back what it had.
#[test]
fn rare_lines_and_patterns() {
    let colors = r"{\colortbl;\red255\green0\blue0;\red0\green0\blue255;}";
    let lines =
        r"\brdrt\brdrtriple\brdrw15\brdrl\brdrth\brdrw20\brdrcf1\brdrbtw\brdrs\brdrw5\brsp9\brdrbar\brdrs";
    // The first of the three colours that are written is that of the line, and the second is the mix.
    let pattern = r"\cbpat1\cfpat3\shading2500";
    let colors = colors.replace(r"\red0\", r"\red9\green9\blue9;\red0\");
    let rtf = format!(r"{{\rtf1{colors}\pard{lines}{pattern} a\par\pard\bghoriz\cbpat1 b\par}}");
    has(&rtf, &[lines, pattern, r"\bghoriz\cbpat1"], &[]);
    let mut document = read(&rtf);
    let Block::Paragraph(p) = &mut document.sections[0].blocks[0] else { panic!() };
    let borders = p.props.borders.as_mut().unwrap();
    assert_eq!(borders.sides.top.unwrap().width, Length::twips(15));
    assert_eq!(borders.sides.left.unwrap().width, Length::twips(40));
    assert_eq!(borders.between.unwrap().width, Length::twips(5));
    assert_eq!(p.props.background, Some(Color::Rgb(Rgb::from_bytes([191, 0, 64]))));
    // If they are others now, those hold.
    borders.sides.left = None;
    p.props.background = Some(Color::Auto);
    let written = String::from_utf8(save(&document, &Limits::default()).unwrap().0).unwrap();
    let now = r"\pard\plain\brdrt\brdrs\brdrw15\brdrbtw\brdrs\brdrw5\fs24";
    assert!(written.contains(now) && !written.contains("shading"), "{written}");
}

/// LibreOffice says in a style only what differs from the one it is based on, and nothing of the rest in the text.
#[test]
fn lines_of_the_style_below() {
    let line = r"\box\brdrdb\brdrw20\brsp60\cbpat1\sbauto1\hyphpar0";
    let none = r"\brdrt\brdrnone\brdrl\brdrnone\brdrb\brdrnone\brdrr\brdrnone";
    let file = |generator: &str| {
        let sheet = format!(
            r"{{\stylesheet{{\s3\sbasedon2\i Grand;}}{{\s1{line} Base;}}{{\s2\sbasedon1\b Child;}}{{\s4\sbasedon1{none}\sbauto0\hyphpar1 Bare;}}}}"
        );
        let text = format!(
            r"\pard\plain\s1{line} a\par\pard\plain\s2\b b\par\pard\plain\s3\b\i c\par\pard\plain\s4{none}\sbauto0\hyphpar1 d\par\pard\plain\s2\b{none}\cbpat2 e\par\pard\plain\s1 f\par"
        );
        let colors = r"{\colortbl;\red255\green0\blue0;\red0\green255\blue0;}";
        read(&format!(r"{{\rtf1{colors}{sheet}{{\*\generator {generator};}}\hyphauto1{text}}}"))
    };
    // Whether there are lines, which colour is behind it, whether words are parted, and the room above it is up to the program.
    let look = |paras: &ParaProps, own: &[Own]| {
        let color = match paras.background {
            Some(Color::Rgb(rgb)) => rgb.to_bytes(),
            _ => [0; 3],
        };
        let has_lines = paras.borders.is_some_and(|borders| borders.sides.left.is_some());
        (has_lines, color, paras.hyphenation == Some(true), own.iter().any(|own| own.key == "spacing"))
    };
    let styles = |document: &Document| -> Vec<_> {
        let full = document.styles_in_full(&mut Budget::new(&Limits::default())).unwrap();
        let styles = document.styles.iter().zip(full);
        styles.map(|(style, (_, paras))| look(&paras.over(&document.default_paras), &style.own)).collect()
    };
    let paragraphs = |document: &Document| -> Vec<_> {
        let paragraphs = document.sections[0].blocks.iter().map(|block| match block {
            Block::Paragraph(p) => look(&document.paras_at(&p.props, p.style), &p.own),
            Block::Table(_) => panic!(),
        });
        paragraphs.collect()
    };
    let (red, green, white) = ([255, 0, 0], [0, 255, 0], [0; 3]);
    let (all, plain) = ((true, red, false, true), (false, white, true, false));
    let document = file("LibreOffice/26.2");
    assert_eq!(styles(&document), [all, all, all, (false, red, true, false)]);
    // What a style says itself is said again in the text, or does not hold there.
    let expected = [all, all, all, (false, red, true, false), (false, green, false, true), plain];
    assert_eq!(paragraphs(&document), expected);
    // It takes over what is not said, so it is said that there is none.
    let bytes = save(&document, &Limits::default()).unwrap().0;
    let written = String::from_utf8(bytes).unwrap();
    assert!(
        written.contains(&format!(r"\snext3 Child;}}{0}{{\s4\sb100{none}\cbpat1\hyphpar1", '\n')),
        "{written}"
    );
    assert!(written.contains(&format!(r"\pard\plain\s2\sb0{none}\cbpat0\hyphpar1\fs24{{")), "{written}");
    // Others say everything everywhere.
    let document = file("Riched20 10.0");
    assert_eq!(styles(&document)[2], plain);
    assert_eq!(paragraphs(&document)[1], plain);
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
    let rtf = r"{\rtf1\trowd\trgaph100\trpaddl50\trpaddfl3\trpaddr50\trpaddfr3\clbrdrt\brdrth\brdrw15\clbrdrb\brdrw15\brdrth\clbrdrl\brdrw15\brdrs\cellx1000\pard\intbl a\cell\row\pard\brdrt\brdrs b}";
    let lines = r"\clbrdrt\brdrs\brdrw30\clbrdrl\brdrs\brdrw15\clbrdrb\brdrs\brdrw30\cellx1000";
    has(rtf, &[r"\trgaph50", lines], &[]);
    has(r"{\rtf1\trowd\trgaph100\trpaddl50\cellx1000\pard\intbl a\cell\row}", &[r"\trgaph100"], &[]);
    let above = r"{\rtf1\trowd\trgaph100\trpaddt60\trpaddft3\trpaddb70\cellx1000\pard\intbl a\cell\row}";
    let written =
        r"\trgaph100\trpaddl100\trpaddfl3\trpaddt60\trpaddft3\trpaddb0\trpaddfb3\trpaddr100\trpaddfr3";
    has(above, &[written], &[]);
    // A cell says it with the words for the top and the left the other way round.
    let own = r"{\rtf1\trowd\trgaph100\clpadt60\clpadft3\clpadl70\clpadfl3\clpadb0\clpadfb3\cellx1000\pard\intbl a\cell\row}";
    let written =
        r"\trgaph60\trpaddl60\trpaddfl3\trpaddt70\trpaddft3\trpaddb0\trpaddfb3\trpaddr100\trpaddfr3";
    has(own, &[written], &[]);
}

/// Without `\chftn` the mark of a note is the text before it.
#[test]
fn notes_with_a_typed_mark() {
    let rtf = r"{\rtf1 a{\super 1{\footnote{\super 1} b\par}} c2{\footnote\tab  2}{\super *{\footnote * d}}}";
    let document = read(rtf);
    let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
    let kinds: Vec<_> = p.inlines.iter().map(|inline| &inline.kind).collect();
    let text = |text: &str| InlineKind::Text(text.into());
    let note = |n| InlineKind::Note(NoteId(n));
    // The first two are the numbers that the notes have anyway.
    assert_eq!(kinds, [&text("a"), &note(0), &text(" c"), &note(1), &note(2)]);
    let marks: Vec<_> = document.notes.iter().map(|note| note.mark.as_deref()).collect();
    assert_eq!(marks, [None, None, Some("*")]);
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
    // A sign of a font is not in a group of its own there, as it is elsewhere.
    let fonts = r"{\fonttbl{\f0 Times;}{\f1\fcharset2 Symbol;}}";
    has(
        &format!(r"{{\rtf1{fonts}{{\f1\super\'2a{{\footnote d}}}}}}"),
        &[r"\super\f1\u-4054\'2a{\footnote"],
        &[r"{\f1\u-4054"],
    );
    // Also if the note is in no group with it.
    has(r"{\rtf1 {\super *}{\footnote * d}}", &[r"\super*{\footnote"], &[]);
    // What is no mark stays in the text.
    for (rtf, mark, before) in [
        (r"word{\footnote b}", "", "word"),
        (r"{word{\footnote b}}", "", "word"),
        (r"{word a){\footnote a) b}}", "a)", "word "),
        (r"word {[1]{\footnote b}}", "[1]", "word "),
        (r"word {\super 1, 2}{\footnote b}", "2", "word 1, "),
        (r"{\super a\'e9\b b{\footnote b}}", "b", "aé"),
    ] {
        let document = read(&format!(r"{{\rtf1 {rtf}}}"));
        let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
        let text = p.inlines.iter().filter_map(|inline| match &inline.kind {
            InlineKind::Text(text) => Some(&text[..]),
            _ => None,
        });
        assert_eq!(
            (document.notes[0].mark.as_deref(), text.collect::<String>()),
            (Some(mark), before.to_owned())
        );
    }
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

#[test]
fn letters_closer_in_pairs() {
    let document = read(
        r"{\rtf1{\stylesheet{\s0 Normal;}{\s1\kerning28 one;}}\pard\plain\s1\kerning28 a{\kerning0 b}\par}",
    );
    assert_eq!(document.styles[1].chars.kerning, Some(Length::points(14)));
    has(
        r"{\rtf1{\stylesheet{\s0 Normal;}{\s1\kerning28 one;}}\pard\plain\s1\kerning28 a{\kerning0 b}\par}",
        &[r"\kerning28 a", r"\kerning0 b"],
        &[],
    );
}

/// What has very many fields in each other can still be read again.
#[test]
fn fields_in_each_other() {
    let nest = |kind: FieldKind, depth: usize| {
        let mut inline = Inline::new(InlineKind::Text("a".into()));
        for _ in 0..depth {
            let field = Field { kind: kind.clone(), result: vec![inline] };
            inline = Inline::new(InlineKind::Field(field));
        }
        let blocks = vec![Block::Paragraph(Paragraph { inlines: vec![inline], ..Paragraph::default() })];
        let document =
            Document { sections: vec![Section { blocks, ..Section::default() }], ..Document::default() };
        let (bytes, losses) = save(&document, &Limits::default()).unwrap();
        let written = String::from_utf8(bytes).unwrap();
        read(&written);
        (written.matches("\\field{").count(), losses.count(What::Field))
    };
    assert_eq!(nest(FieldKind::Link("b".into()), 30), (30, 0));
    assert_eq!(nest(FieldKind::Word("QUOTE".into()), 90), (30, 60));
}
