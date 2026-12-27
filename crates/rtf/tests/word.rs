//! What files by Word have that changes where text stands, one thing at a time. All of it is made by hand.

use docmeleon_core::{Length, Limits};
use docmeleon_rtf::{open, save};
use docmeleon_text::*;

fn read(rtf: &str) -> Document {
    open(rtf.as_bytes(), &Limits::default()).unwrap().0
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

/// The font of spaces that are wider is that of letters of East Asia.
#[test]
fn the_default_font_for_east_asia() {
    let fonts = r"{\fonttbl{\f0 Times;}{\f1 Arial;}{\f2 Times;}}";
    has(&format!(r"{{\rtf1\deff0\stshfdbch2{fonts}a  b}}"), &[r"\deff0\stshfdbch0"], &[r"\dntblnsbdb"]);
    has(&format!(r"{{\rtf1\deff0\stshfdbch1{fonts}a  b}}"), &[], &[r"\stshfdbch", r"\dntblnsbdb"]);
    has(&format!(r"{{\rtf1\deff0\stshfdbch0{fonts}a b}}"), &[], &[r"\stshfdbch"]);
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

/// Rows of different widths. LibreOffice needs to be told.
#[test]
fn rows_that_end_elsewhere() {
    let rows = r"{\rtf1\trowd\trleft100\cellx1000\cellx2000\pard\intbl a\cell b\cell\row\trowd\trleft0\cellx2500\pard\intbl c\cell\row\pard d}";
    let written = again(rows);
    let row = |n: usize| written.split(r"\trowd").nth(n).unwrap().split(r"\pard").next().unwrap();
    assert!(row(1).contains(r"\trftsWidthB3\trwWidthB100\trftsWidthA3\trwWidthA500\cellx1000"), "{written}");
    assert!(!row(2).contains("Width"), "{written}");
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
