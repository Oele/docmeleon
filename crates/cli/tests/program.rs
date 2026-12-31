//! The program as a whole.

use std::path::PathBuf;
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_docmeleon")).args(args).output().unwrap()
}

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn notes_with_a_mark_of_their_own() {
    let folder = folder("notes");
    let path = folder.join("a.rtf").to_str().unwrap().to_owned();
    let counted = |text: &str| format!(r"{{\super\chftn}}{{\footnote\pard\plain {{\super\chftn}} {text}}}");
    let marked = r"{\super *}{\footnote\pard\plain {\super *} own}";
    std::fs::write(&path, format!(r"{{\rtf1 a{} b{marked} c{}\par}}", counted("one"), counted("two")))
        .unwrap();
    let text = String::from_utf8(run(&["--text", &path]).stdout).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    assert_eq!(lines[0], "a[1] b[*] c[2]");
    assert_eq!(lines.iter().map(|line| &line[..3]).collect::<Vec<_>>()[1..], ["[1]", "[*]", "[2]"]);
}

#[test]
fn converts_and_never_over_a_file() {
    let folder = folder("converts");
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    std::fs::write(path("a.rtf"), br"{\rtf1 one\tab two{\*\annotation x}\par three}").unwrap();

    let done = run(&["--text", &path("a.rtf")]);
    assert_eq!((done.status.code(), &done.stdout[..]), (Some(0), &b"one\ttwo\nthree\n"[..]));
    assert!(String::from_utf8(done.stderr).unwrap().starts_with("comment: left out, 1 ×"));

    assert_eq!(run(&[&path("a.rtf"), &path("b.rtf")]).status.code(), Some(0));
    assert_eq!(run(&["--text", &path("b.rtf")]).stdout, b"one\ttwo\nthree\n");
    let was = std::fs::read(path("a.rtf")).unwrap();
    assert_eq!(run(&[&path("b.rtf"), &path("a.rtf")]).status.code(), Some(1));
    assert_eq!(std::fs::read(path("a.rtf")).unwrap(), was);

    let about = run(&[&path("b.rtf")]);
    assert!(String::from_utf8(about.stdout).unwrap().contains("1 section, 2 paragraphs, 0 styles"));
}

#[test]
fn pictures_that_programs_of_today_do_not_show() {
    let folder = folder("pictures");
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    // QuickDraw's: a square.
    let pict = "0017000000000014002811013100020002000900 09ff00";
    std::fs::write(path("a.rtf"), format!(r"{{\rtf1 {{\pict\macpict\picw40\pich20 {pict}}}\par}}")).unwrap();
    let has = |file: &str, name: &str| {
        let data = std::fs::read(path(file)).unwrap();
        data.windows(name.len()).any(|part| part == name.as_bytes())
    };
    assert_eq!(run(&[&path("a.rtf"), &path("old.docx")]).status.code(), Some(0));
    assert_eq!(run(&["--pictures", &path("a.rtf"), &path("new.docx")]).status.code(), Some(0));
    assert_eq!(["old.docx", "new.docx"].map(|file| has(file, "image1.pict")), [true, false]);
    assert_eq!(["old.docx", "new.docx"].map(|file| has(file, "image1.svg")), [false, true]);
}

#[test]
fn says_what_is_wrong() {
    let folder = folder("wrong");
    let path = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    std::fs::write(path("a.txt"), "no document").unwrap();
    for (args, status) in [
        (vec![], 2),
        (vec!["--what".to_owned()], 2),
        (vec![path("not there")], 1),
        (vec![path("a.txt")], 1),
        (vec![path("a.txt"), path("b.xyz")], 1),
        (vec![path("a.txt"), path("b.wp4")], 1),
    ] {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let done = run(&args);
        assert_eq!(done.status.code(), Some(status), "{args:?}");
        assert!(done.stdout.is_empty() && !done.stderr.is_empty(), "{args:?}");
    }
    let formats = [
        "doc   Word 97 to 2003",
        "doc   Word 6 and 95, to read only",
        "doc   Word 1 and 2 for Windows, to read only",
        "doc   Word 3 to 5 for the Macintosh, to read only",
        "docx  Word 2007 and later",
        "xml   XML of Word 2003, to read only",
        "cwk   ClarisWorks and AppleWorks, to read only",
        "sam   Ami Pro, to read only",
        "awp   AppleWorks for the Apple II, to read only",
        "sdw   StarWriter, to read only",
        "602   Text602, to read only",
        "pfs   PFS:Write, to read only",
        "lwp   Word Pro, to read only",
        "pw    ProWrite, to read only",
        "ww    Wordworth, to read only",
        "fw    Final Writer, to read only",
        "kw    KindWords, to read only",
        "pap   Papyrus, to read only",
        "awgs  AppleWorks GS, to read only",
        "aw    Applix Words, to read only",
        "stw   Atari Works, to read only",
        "ws2   WordStar 2000, to read only",
        "wsd   WordStar for Windows, to read only",
        "twd   Tempus Word, to read only",
        "pgf   Paige, to read only",
        "dwp   DeScribe, to read only",
        "lwp   IBM Works for OS/2, to read only",
        "fw3   Framework, to read only",
        "chi   ChiWriter, to read only",
        "psw   Pocket Word, to read only",
        "jtd   Ichitaro, to read only",
        "dgs   Dagesh and Accent, to read only",
        "jw    JustWrite and Q&A Write for Windows, to read only",
        "stw   ST Writer, to read only",
        "doc   DeskMate, to read only",
        "ctx   Clearlook, to read only",
        "ptx   Protext, to read only",
        #[cfg(feature = "hangul")]
        "hwp   Hangul, to read only",
        "tmd   TextMaker, to read only",
        "wrd   Psion Word, to read only",
        "doc   Quill, to read only",
        "wd5   Word for DOS",
        "doc   Word 1 for the Macintosh, to read only",
        "mw    MacWrite 1 to 5",
        "mw2   MacWrite II, to read only",
        "mwp   MacWrite Pro, to read only",
        "fwr   FullWrite, to read only",
        "doc   1st Word, to read only",
        "sdo   Signum!, to read only",
        "abw   AbiWord, to read only",
        "rft   DCA/RFT, to read only",
        "000   GeoWrite, to read only",
        "odt   OpenDocument text",
        "sxw   OpenOffice 1 text, to read only",
        "rtf   Rich Text Format",
        "nis   Nisus and Nisus Writer, to read only",
        "txt   SimpleText and TeachText, to read only",
        "wps   Works for the Macintosh, to read only",
        "wps   Works for DOS, and 2 to 4 for Windows, to read only",
        "wps   Works 5 and later for Windows, to read only",
        "wp4   WordPerfect 4, to read only",
        "wpm   WordPerfect 2 and 3 for the Macintosh, to read only",
        "wp5   WordPerfect 5.0 and 5.1",
        "wpd   WordPerfect 6 and later",
        "ws    WordStar",
        "wri   Windows Write",
        "wn    WriteNow 3 and 4",
        "wn2   WriteNow 1 and 2",
    ];
    let shown = String::from_utf8(run(&["--formats"]).stdout).unwrap();
    let notice = shown.strip_prefix(&formats.map(|format| format!("{format}\n")).concat()).unwrap();
    // Hancom asks for a sentence, where its format can be read.
    assert_eq!(notice.contains("본 제품은 한글과컴퓨터의"), cfg!(feature = "hangul"));
    assert_eq!(notice.is_empty(), !cfg!(feature = "hangul"));
    assert!(run(&["--help"]).stdout.ends_with(notice.as_bytes()));
}
