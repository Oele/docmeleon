//! What control words mean, one thing at a time.

use docmeleon_core::{Error, How, Length, Limits, Unit, What};
use docmeleon_rtf::{open, save};
use docmeleon_text::*;

fn read(rtf: &[u8]) -> Document {
    let (document, losses) = open(rtf, &Limits::default()).unwrap();
    assert!(losses.is_empty(), "{}: {losses:?}", rtf.escape_ascii());
    document
}

/// What is lost, and the document.
fn lost(rtf: &[u8]) -> (Vec<(What, How)>, Document) {
    let (document, losses) = open(rtf, &Limits::default()).unwrap();
    (losses.iter().map(|loss| (loss.what, loss.how)).collect(), document)
}

fn inline(inline: &Inline, out: &mut String) {
    match &inline.kind {
        InlineKind::Text(text) => out.push_str(text),
        InlineKind::Tab => out.push('→'),
        InlineKind::LineBreak => out.push('↵'),
        InlineKind::Break(_) => out.push('⤓'),
        InlineKind::Note(_) => out.push('†'),
        InlineKind::NoteNumber => out.push('#'),
        InlineKind::Picture(_) => out.push('▣'),
        InlineKind::Field(field) => {
            out.push('<');
            field.result.iter().for_each(|i| self::inline(i, out));
            out.push('>');
        }
        InlineKind::Bookmark(Bookmark::Start(name)) => out.push_str(&format!("‹{name}")),
        InlineKind::Bookmark(Bookmark::End(name)) => out.push_str(&format!("{name}›")),
        _ => out.push('?'),
    }
}

/// Blocks as text: `¶` ends a paragraph, `[ | ]` is a row.
fn text(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Paragraph(p) => {
                p.typed_label().iter().for_each(|i| inline(i, &mut out));
                p.inlines.iter().for_each(|i| inline(i, &mut out));
                out.push('¶');
            }
            Block::Table(table) => {
                for row in &table.rows {
                    let cells: Vec<String> = row.cells.iter().map(|cell| text(&cell.blocks)).collect();
                    out.push_str(&format!("[{}]", cells.join("|")));
                }
            }
        }
    }
    out
}

fn body(document: &Document) -> String {
    document.sections.iter().map(|section| text(&section.blocks)).collect::<Vec<_>>().join("§")
}

fn paragraphs(document: &Document) -> Vec<&Paragraph> {
    let blocks = document.sections.iter().flat_map(|section| &section.blocks);
    blocks.filter_map(|block| if let Block::Paragraph(p) = block { Some(p) } else { None }).collect()
}

#[test]
fn text_and_paragraphs() {
    for (rtf, expected) in [
        (&br"{\rtf1}"[..], "¶"),
        (br"{\rtf1 a}", "a¶"),
        (br"{\rtf1 a\par}", "a¶"),
        (br"{\rtf1 a\par\par}", "a¶¶"),
        (b"{\\rtf1 a\r\nb\\\nc\\\rd}", "ab¶c¶d¶"),
        (br"{\rtf1 a\tab b\line c\~d\_e\-f\{\}\\}", "a→b↵c\u{a0}d\u{2011}e\u{ad}f{}\\¶"),
        (b"{\\rtf1 a\tb}", "a→b¶"),
        (br"{\rtf1 a\sect b}", "a¶§b¶"),
        (br"{\rtf1 a\sect}", "a¶"),
        (br"{\rtf1 a\page b\column c}", "a⤓b⤓c¶"),
        (br"{\rtf1 \emdash\endash\bullet\lquote\rquote\ldblquote\rdblquote}", "—–•‘’“”¶"),
        (br"{\rtf1 a{\*\bkmkend x}b} what follows", "ax›b¶"),
    ] {
        assert_eq!(body(&read(rtf)), expected, "{}", rtf.escape_ascii());
    }
}

#[test]
fn characters() {
    for (rtf, expected) in [
        (&br"{\rtf1\ansi caf\'e9 \'80}"[..], "café €¶"),
        (br"{\rtf1\mac caf\'8e}", "café¶"),
        (br"{\rtf1\pc caf\'82}", "café¶"),
        (br"{\rtf1\ansi\ansicpg1251 \'c4\'e0}", "Да¶"),
        // The font knows better, and one character may take two bytes, in whatever way each is written.
        (br"{\rtf1\ansi{\fonttbl{\f0 A;}{\f1\fcharset204 B;}{\f2\fcharset128 C;}}\'c4{\f1 \'c4\'e0}\f2 \'93\'fa\'96\'7b}", "ÄДа日本¶"),
        (br"{\rtf1{\fonttbl{\f3\fnil\fcharset2 Wingdings;}}\f3 \'fc a}", "\u{f0fc}\u{20}\u{f061}¶"),
        // A character stands in for the one with a number, unless none does.
        (br"{\rtf1 \u8364?a\u8364 b\uc0\u8364 c}", "€a€€c¶"),
        (br"{\rtf1 {\uc2\u8364 ab}\u8364 cd}", "€€d¶"),
        (br"{\rtf1 \u8364\'80\u8364\tab a\uc3\u8364\'80{b}}", "€€a€b¶"),
        (br"{\rtf1 \u-10179?\u-8704?\u-3?}", "😀\u{fffd}¶"),
        (br"{\rtf1 \u128512?}", "😀¶"),
        (br"{\rtf1{\upr{old}{\*\ud{new \u8364?}}}}", "new €¶"),
    ] {
        assert_eq!(body(&read(rtf)), expected, "{}", rtf.escape_ascii());
    }
    let (what, document) = lost(br"{\rtf1 \u-10179?a\u-8704?}");
    assert_eq!(
        (what, body(&document).as_str()),
        (vec![(What::Character, How::Replaced)], "\u{fffd}a\u{fffd}¶")
    );
}

#[test]
fn looks_of_characters() {
    let document = read(
        br"{\rtf1\deff1{\fonttbl{\f1 Geneva;}{\f2 New York;}}{\colortbl;\red255\green0\blue0;}\fs24 a{\b\i b\b0 c}\ul\fs18\cf1\up6 d\plain\f2 e}",
    );
    let inlines = &paragraphs(&document)[0].inlines;
    let props: Vec<&CharProps> = inlines.iter().map(|i| &i.props).collect();
    assert_eq!(document.default_chars.font.as_deref(), Some("Geneva"));
    assert_eq!(*props[0], CharProps::default());
    assert_eq!(*props[1], CharProps { bold: Some(true), italic: Some(true), ..CharProps::default() });
    assert_eq!(*props[2], CharProps { italic: Some(true), ..CharProps::default() });
    assert_eq!(props[3].size, Some(Length::points(9)));
    assert_eq!(props[3].position, Some(Position::Raised(Length::points(3))));
    assert_eq!(props[3].underline, Some(Underline::Single));
    assert_eq!(*props[4], CharProps { font: Some("New York".into()), ..CharProps::default() });
}

#[test]
fn styles_say_only_what_differs() {
    let document = read(
        br"{\rtf1{\stylesheet{\s0\fs20 Normal;}{\s1\sb240\b\fs28\sbasedon0\snext0 heading 1;}{\*\cs5\additive\i emphasis;}}\
\pard\plain\s1\sb240\b\fs28 One{\cs5\i two}\par\pard\plain\s1\sb100\fs28 three\par\pard\plain\fs20 four\par}",
    );
    assert_eq!(document.styles.len(), 3);
    let heading = &document.styles[1];
    assert_eq!(
        (heading.name.as_str(), heading.based_on, heading.next),
        ("heading 1", Some(StyleId(0)), Some(StyleId(0)))
    );
    assert_eq!(
        heading.chars,
        CharProps { bold: Some(true), size: Some(Length::points(14)), ..CharProps::default() }
    );
    let all = paragraphs(&document);
    // The empty paragraph before it, by the end of the line.
    let [_, one, three, four] = all[..] else { panic!("{}", body(&document)) };
    assert_eq!(
        (one.style, &one.props, &one.mark),
        (Some(StyleId(1)), &ParaProps::default(), &CharProps::default())
    );
    assert_eq!(one.inlines[0].props, CharProps::default());
    assert_eq!((one.inlines[1].style, &one.inlines[1].props), (Some(StyleId(2)), &CharProps::default()));
    // What the style has and the text has not, is off in the text.
    assert_eq!(three.props, ParaProps { above: Some(Length::points(5)), ..ParaProps::default() });
    assert_eq!(three.inlines[0].props, CharProps { bold: Some(false), ..CharProps::default() });
    assert_eq!((four.style, &four.inlines[0].props), (Some(StyleId(0)), &CharProps::default()));
}

/// The style sheets of LibreOffice say only what differs, and its text only what its own style says.
#[test]
fn styles_of_libreoffice() {
    let sheet = br"{\rtf1{\stylesheet{\s0\sa100\i\fs20 Normal;}{\s1\sb240\b\sbasedon0 heading 1;}}";
    let text = br"\pard\plain\s1\sb240\b a{\b0 b}\par\pard\plain\s1 c\par}";
    let generator = br"{\*\generator LibreOffice/26.2 Linux;}";
    let document = read(&[&sheet[..], generator, text].concat());
    assert_eq!(document.styles[1].chars, CharProps { bold: Some(true), ..CharProps::default() });
    let [one, two] = paragraphs(&document)[..] else { panic!() };
    assert_eq!((&one.props, &one.inlines[0].props), (&ParaProps::default(), &CharProps::default()));
    assert_eq!(one.inlines[1].props, CharProps { bold: Some(false), ..CharProps::default() });
    assert_eq!(two.props, ParaProps { above: Some(Length::ZERO), ..ParaProps::default() });
    assert_eq!(two.inlines[0].props, CharProps { bold: Some(false), ..CharProps::default() });
    // Of all others it is off.
    let document = read(&[&sheet[..], text].concat());
    let heading = CharProps {
        bold: Some(true),
        italic: Some(false),
        size: Some(Length::points(12)),
        ..CharProps::default()
    };
    assert_eq!(document.styles[1].chars, heading);
}

#[test]
fn looks_of_paragraphs() {
    let document = read(br"{\rtf1\pard\qj\li720\fi-360\tqr\tldot\tx9000\tx1000\sl-240\keepn\outlinelevel0 a\par\sl360\slmult1 b\par\pard c}");
    let all = paragraphs(&document);
    let props = &all[0].props;
    assert_eq!(
        (props.alignment, props.keep_with_next, props.outline_level),
        (Some(Alignment::Justify), Some(true), Some(1))
    );
    assert_eq!((props.left, props.first_line), (Some(Length::twips(720)), Some(Length::twips(-360))));
    assert_eq!(props.line_spacing, Some(LineSpacing::Exactly(Length::points(12))));
    let tab = |n, kind, leader| TabStop { position: Length::twips(n), kind, leader };
    let tabs = vec![tab(1000, TabKind::Left, TabLeader::None), tab(9000, TabKind::Right, TabLeader::Dots)];
    assert_eq!(props.tabs, Some(tabs));
    assert_eq!(all[1].props.line_spacing, Some(LineSpacing::Multiple(Lines::new(3, 2))));
    assert_eq!(all[2].props, ParaProps::default());
}

#[test]
fn tables() {
    for (rtf, expected) in [
        (&br"{\rtf1\trowd\cellx100\cellx200\pard\intbl a\cell b\par c\cell\row\pard d}"[..], "[a¶|b¶c¶]d¶"),
        // The definition holds until there is another.
        (br"{\rtf1\trowd\cellx100\pard\intbl a\cell\row b\cell\row\pard d}", "[a¶][b¶]d¶"),
        // As Word 97 and later write it: the properties before and after the cells.
        (br"{\rtf1\trowd\cellx100\pard\intbl a\cell\pard\intbl{\trowd\cellx100\row}\pard d}", "[a¶]d¶"),
        // A cell that is one with the one before.
        (br"{\rtf1\trowd\clmgf\cellx100\clmrg\cellx200\cellx300\pard\intbl a\cell\cell b\cell\row}", "[a¶|b¶]"),
        (
            br"{\rtf1\trowd\cellx500\pard\intbl a\par\pard\intbl\itap2 b\nestcell{\nonesttables\par}\pard\intbl\itap2 c\nestcell{\*\nesttableprops\trowd\cellx100\cellx200\nestrow}\pard\intbl\itap1 d\cell\row}",
            "[a¶[b¶|c¶]d¶]",
        ),
    ] {
        assert_eq!(body(&read(rtf)), expected, "{}", rtf.escape_ascii());
    }
    let (what, document) = lost(br"{\rtf1\trowd\cellx100\cellx200\pard\intbl a\cell\row\pard b}");
    assert_eq!((what, body(&document).as_str()), (vec![(What::Damage, How::Approximated)], "[a¶|¶]b¶"));
    let (what, document) = lost(br"{\rtf1\trowd\cellx100\pard\intbl a\cell b}");
    assert_eq!((what, body(&document).as_str()), (vec![(What::Damage, How::Approximated)], "[a¶|b¶]"));
}

#[test]
fn notes_and_fields() {
    let document = read(br"{\rtf1 a{\super\chftn{\footnote\pard\plain{\super\chftn} one\par two}}b{\chftn{\footnote\ftnalt three\par}}}");
    assert_eq!(body(&document), "a†b†¶");
    let notes: Vec<_> = document.notes.iter().map(|note| (note.kind, text(&note.blocks))).collect();
    // `\par` stands between the paragraphs of a note.
    assert_eq!(notes, [(NoteKind::Footnote, "# one¶two¶".into()), (NoteKind::Endnote, "three¶¶".into())]);

    let document = read(
        br#"{\rtf1 {\field{\*\fldinst{ HYPERLINK "http://a.b/" }}{\fldrslt{\ul here}}} \chpgn{\field\fldedit{\*\fldinst PAGE \\* MERGEFORMAT}{\fldrslt 3}}}"#,
    );
    assert_eq!(body(&document), "<here> <><3>¶");
    let kinds: Vec<FieldKind> = paragraphs(&document)[0]
        .inlines
        .iter()
        .filter_map(|i| if let InlineKind::Field(field) = &i.kind { Some(field.kind.clone()) } else { None })
        .collect();
    assert_eq!(kinds, [FieldKind::Link("http://a.b/".into()), FieldKind::PageNumber, FieldKind::PageNumber]);

    // A result of more than a paragraph stands by itself.
    let (what, document) = lost(br"{\rtf1 a{\field{\*\fldinst TOC}{\fldrslt b\par c}}d}");
    assert_eq!((what, body(&document).as_str()), (vec![(What::Field, How::Replaced)], "ab¶cd¶"));
}

#[test]
fn pages() {
    let document = read(
        br"{\rtf1\paperw11906\margl1000\facingp{\headerr r\par}{\headerl l\par}\titlepg{\footerf f\par}\pgnstarts5\pgnrestart a\sect\sectd\sbknone\cols2 b}",
    );
    let [one, two] = &document.sections[..] else { panic!() };
    assert_eq!((one.page.width, one.page.margins.left), (Length::twips(11906), Length::twips(1000)));
    assert_eq!((one.page.height, one.page.margins.right), (Length::twips(15840), Length::twips(1800)));
    assert_eq!((one.first_page, one.first_page_differs, document.even_pages_differ), (Some(5), true, true));
    let of = |blocks: &Option<Vec<Block>>| blocks.as_deref().map(text);
    assert_eq!(
        (of(&one.headers.other), of(&one.headers.even), of(&one.headers.first)),
        (Some("r¶".into()), Some("l¶".into()), None)
    );
    assert_eq!(of(&one.footers.first), Some("f¶".into()));
    assert_eq!((two.start, two.columns.count, two.first_page), (SectionStart::Continuous, 2, None));
    assert_eq!((two.page.width, two.headers.other.is_none()), (Length::twips(11906), true));
}

#[test]
fn pictures_and_drawings() {
    let document = read(br"{\rtf1{\*\shppict{\pict\pngblip\picwgoal1000\pichgoal500\picscalex50\piccropl200 00fF 1}}{\nonshppict{\pict\wmetafile8 00}}}");
    let InlineKind::Picture(placed) = &paragraphs(&document)[0].inlines[0].kind else { panic!() };
    assert_eq!((placed.width, placed.height), (Some(Length::twips(400)), Some(Length::twips(500))));
    assert_eq!(placed.crop.left, Length::twips(100));
    assert_eq!((document.pictures.len(), &document.pictures[0].data[..]), (1, &[0, 0xff][..]));

    // A scale that was rounded down to nothing.
    let (what, document) =
        lost(br"{\rtf1{\pict\pngblip\picwgoal20000\pichgoal10000\picscalex0\picscaley1 00}}");
    let InlineKind::Picture(placed) = &paragraphs(&document)[0].inlines[0].kind else { panic!() };
    assert_eq!((placed.width, placed.height), (Some(Length::twips(100)), Some(Length::twips(100))));
    assert_eq!(what, [(What::Picture, How::Approximated)]);

    // Too large to be written again as it is.
    let document = read(br"{\rtf1{\pict\pngblip\piccropt2000000000\picscaley200 00}}");
    let InlineKind::Picture(placed) = &paragraphs(&document)[0].inlines[0].kind else { panic!() };
    assert_eq!(placed.crop.top, Length::twips((i32::MAX / 8).into()));

    // Some program writes these with a capital.
    let document = read(br"{\rtf1{\pict\wmetafile1\picw366\pich47\picwGoal5490\pichGoal705 01}}");
    let InlineKind::Picture(placed) = &paragraphs(&document)[0].inlines[0].kind else { panic!() };
    assert_eq!((placed.width, placed.height), (Some(Length::twips(5490)), Some(Length::twips(705))));

    let binary = read(b"{\\rtf1{\\pict\\jpegblip\\bin4 }{\\\\}b}");
    assert_eq!((&binary.pictures[0].data[..], body(&binary).as_str()), (&b"}{\\\\"[..], "▣b¶"));

    let (what, document) =
        lost(br"{\rtf1 a{\shp{\*\shpinst{\sp{\sn x}{\sv 1}}{\shptxt in\par box\par}}{\shprslt old}}b\par c}");
    assert_eq!((what, body(&document).as_str()), (vec![(What::Object, How::Replaced)], "ab¶in¶box¶c¶"));
    let (_, document) = lost(br"{\rtf1 a{\object\objemb{\*\objclass X}{\*\objdata 00}{\result b}}c}");
    assert_eq!(body(&document), "abc¶");
}

#[test]
fn what_has_no_place_is_told() {
    let (what, document) = lost(
        br"{\rtf1{\listtext 1.\tab}a{\*\bkmkstart x}{\deleted gone}{\*\annotation c}{\embo d}{\*\something new}\qd\brdrb\brdrs\brdrw10 e}",
    );
    assert_eq!(body(&document), "1.→a‹xde¶");
    use How::*;
    let mut expected = vec![
        (What::List, Replaced),
        (What::Revision, Dropped),
        (What::Comment, Dropped),
        (What::CharacterFormat, Dropped),
        (What::Unknown, Dropped),
        (What::ParagraphFormat, Approximated),
    ];
    let mut what = what;
    what.sort();
    expected.sort();
    assert_eq!(what, expected);
}

/// The specification does not say which counts: here the first that has text.
#[test]
fn two_headers_of_a_kind() {
    for (first, second, is, lost_) in
        [("", r"\pard b\par", "b¶", false), (r"\pard a\par", r"\par", "a¶", false), ("a", "b", "a¶", true)]
    {
        let rtf = format!(r"{{\rtf1{{\header {first}}}{{\header {second}}}c}}");
        let (losses, document) = lost(rtf.as_bytes());
        assert_eq!(document.sections[0].headers.other.as_deref().map(text).as_deref(), Some(is), "{rtf}");
        assert_eq!(losses.contains(&(What::Section, How::Dropped)), lost_, "{rtf}");
    }
}

/// Files without lists have the number of an item as text. Word makes it itself, and gives it the looks of the paragraph.
#[test]
fn numbers_of_old_files_look_as_their_paragraph() {
    let looks = |label: &str| {
        let rtf = format!(
            r"{{\rtf1{{\fonttbl{{\f0 A;}}{{\f1 B;}}}}\f0\fs24{{\pntext{label}\tab}}\pard{{\*\pn\pnlvl1\pnb\pndec{{\pntxta .}}}}{{\plain\fs20 a\par}}}}"
        );
        let (losses, document) = lost(rtf.as_bytes());
        assert_eq!(losses, [(What::List, How::Replaced)]);
        let Block::Paragraph(p) = &document.sections[0].blocks[0] else { panic!() };
        let CharProps { font, size, bold, .. } = p.label.as_ref().unwrap().inlines[0].props.clone();
        (font, size.map(|size| size.in_units(Unit::HALF_POINT)), bold)
    };
    assert_eq!(looks(" 1."), (None, Some(20), Some(true)));
    assert_eq!(looks(r"\f1 1."), (Some("B".into()), Some(20), Some(true)));
    assert_eq!(looks(r"\plain\fs30 1."), (None, Some(30), None));
}

/// Some have only what Word makes it from.
#[test]
fn signs_that_only_word_would_make() {
    let label = |pn: &str| {
        let rtf = format!(
            r"{{\rtf1{{\fonttbl{{\f0 A;}}{{\f1\fcharset2 Symbol;}}}}\pard{{\*\pn{pn}}}\f0\fs20 a\par\pard b\par}}"
        );
        let (losses, document) = lost(rtf.as_bytes());
        let labels: Vec<_> = document.sections[0]
            .blocks
            .iter()
            .map(|block| {
                let Block::Paragraph(p) = block else { panic!() };
                p.label.as_ref().map(|label| {
                    let CharProps { font, size, .. } = label.inlines[0].props.clone();
                    let kinds: Vec<_> = label.inlines.iter().map(|inline| inline.kind.clone()).collect();
                    (kinds, font, size)
                })
            })
            .collect();
        (losses, labels)
    };
    let sign = |text: &str, font: &str| {
        let kinds = vec![InlineKind::Text(text.into()), InlineKind::Tab];
        vec![Some((kinds, Some(font.into()), Some(Length::new(20, Unit::HALF_POINT)))), None]
    };
    let replaced = vec![(What::List, How::Replaced)];
    let dot = r"\pnlvlblt\pnf1\pnindent0{\pntxtb \'B7}";
    assert_eq!(label(dot), (replaced.clone(), sign("\u{f0b7}", "Symbol")));
    assert_eq!(label(r"\pnlvl1\pnindent0{\pntxta{\f1 \'B7}}"), (replaced, sign("\u{f0b7}", "Symbol")));
    // Counting is not for a reader.
    assert_eq!(label(r"\pnlvl1\pndec{\pntxta .}"), (vec![(What::List, How::Dropped)], vec![None, None]));
    assert_eq!(label(r"\pnlvlcont{\pntxtb \'B7}"), (vec![], vec![None, None]));
    let both = br"{\rtf1\pard{\pntext -\tab}{\*\pn\pnlvlcont{\pntxtb -}}a\par}";
    let Block::Paragraph(p) = &read(both).sections[0].blocks[0] else { panic!() };
    assert_eq!(p.label, None);
}

/// A group that begins as one thing and goes on as another ends as what it began as.
#[test]
fn damaged_groups() {
    for (inside, note) in [
        (r"\footnote c", "bc¶"),
        (r"\header c", "bc¶"),
        (r"\field c", "b¶"),
        (r"\pict 00", "b¶"),
        (r"\fonttbl c", "b¶"),
        (r"\defchp c", "b¶"),
        (r"\bkmkend c", "b¶"),
        (r"\listtable\listlevel c", "b¶"),
    ] {
        let (losses, document) = lost(format!(r"{{\rtf1 a\chftn{{\footnote b{inside}}}d\par e}}").as_bytes());
        assert!(
            losses.iter().all(|loss| loss.0 == What::Damage) && !losses.is_empty(),
            "{inside}: {losses:?}"
        );
        assert_eq!((body(&document).as_str(), document.notes.len()), ("a†d¶e¶", 1), "{inside}");
        assert_eq!(text(&document.notes[0].blocks), note, "{inside}");
    }
    // This is a word like others, in the result of a field that goes over sections.
    let field = r"{\rtf1{\field{\*\fldinst TOC}{\fldrslt a\par\sect\headery500 b\par}}c}";
    let (losses, document) = lost(field.as_bytes());
    assert_eq!(losses, [(What::Field, How::Replaced)]);
    assert_eq!(document.sections[1].page.header, Length::twips(500));
}

#[test]
fn info() {
    let info =
        read(br"{\rtf1{\info{\title On \'e9;}{\author C}{\author A {\b B}}{\creatim\yr1990}{\doccomm c\'0d\'0ad}}x}")
            .info;
    assert_eq!(
        (info.title.as_deref(), info.author.as_deref(), info.comment.as_deref()),
        (Some("On é;"), Some("A B"), Some("c\nd"))
    );
}

#[test]
fn hostile_files_stop_at_a_limit() {
    let limits = Limits { memory: 10 << 20, work: 10_000_000, depth: 50 };
    let nested = |open: &str, n: usize| format!("{{\\rtf1 {}", open.repeat(n)).into_bytes();
    let columns: Vec<u8> = (1..=100).flat_map(|n| format!("\\colno{n}\\colw100").into_bytes()).collect();
    for rtf in [
        nested("{", 1000),
        nested("{\\field{\\fldrslt ", 1000),
        nested("{\\footnote ", 1000),
        nested("\\itap2000000000\\intbl a\\par", 1),
        nested("\\cellx1", 1_000_000),
        nested("\\par", 1_000_000),
        [&b"{\\rtf1{\\stylesheet"[..], &br"{\s1\sbasedon1\tx5 a;}".repeat(100_000), b"}a}"].concat(),
        nested("\\tx1{", 40),
        [&br"{\rtf1"[..], &br"\tx5".repeat(100_000), &br"{\tx5".repeat(40)].concat(),
        [&br"{\rtf1{\*\moMath{\md{\mdPr{\msepChr "[..], &[b'x'; 5000], b"}}", &br"{\me a}".repeat(100_000)]
            .concat(),
        [&b"{\\rtf1\\cols100"[..], &columns, &br"\sect".repeat(10_000)].concat(),
    ] {
        match open(&rtf, &limits) {
            Err(Error::Limit(_)) => {}
            // The last one is small.
            Ok((document, _)) => assert!(rtf.len() < 1000 && save(&document, &limits).is_ok()),
            Err(error) => panic!("{error}"),
        }
    }
}

/// A file that does not say how far tab stops are apart has them at every half inch.
#[test]
fn the_usual_tab_stops() {
    assert_eq!(read(b"{\\rtf1 a\\par}").default_tab, Some(Length::twips(720)));
    assert_eq!(read(b"{\\rtf1\\deftab300 a\\par}").default_tab, Some(Length::twips(300)));
}

/// Between two paragraphs there is all the room that both ask for, or only the larger.
#[test]
fn room_that_paragraphs_share() {
    assert!(!read(b"{\\rtf1 a\\par}").shared_room);
    let document = read(b"{\\rtf1\\htmautsp a\\par}");
    assert!(document.shared_room && document.own.is_empty());
}
