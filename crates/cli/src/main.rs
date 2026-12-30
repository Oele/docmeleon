//! `docmeleon`: converts documents of word processors, and says what is in them.

mod text;

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

use docmeleon::core::{How, Losses, Place, What};
use docmeleon::{Format, Limits, convert_pictures, open, save};

const USAGE: &str = "\
Usage:
  docmeleon FILE          say what a file is and what is in it
  docmeleon FILE OUT      convert it; the end of OUT's name says to what
  docmeleon --pictures FILE OUT
                          the same, and pictures that programs of today do
                          not show there become PNG, JPEG or SVG
  docmeleon --text FILE   write its text, without any looks
  docmeleon --formats     list the formats

What gets lost is told on the standard error output. OUT may not exist yet.
Exit status: 0 done, 1 not done, 2 not understood.
";

/// What has to be said of the formats that are in here.
#[cfg(feature = "hangul")]
fn notice() -> String {
    use docmeleon::hangul::{NOTICE, NOTICE_IN_ENGLISH};
    format!("\n{NOTICE}\n{NOTICE_IN_ENGLISH}\n")
}

#[cfg(not(feature = "hangul"))]
fn notice() -> String {
    String::new()
}

enum Trouble {
    Usage,
    Failed(String),
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Trouble::Usage) => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
        Err(Trouble::Failed(why)) => {
            eprintln!("docmeleon: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[OsString]) -> Result<(), Trouble> {
    let is = |arg: &OsString, name: &str| arg.to_str() == Some(name);
    match args {
        [arg] if is(arg, "--help") || is(arg, "-h") => print((USAGE.to_owned() + &notice()).as_bytes()),
        [arg] if is(arg, "--version") => {
            print(concat!("docmeleon ", env!("CARGO_PKG_VERSION"), "\n").as_bytes())
        }
        [arg] if is(arg, "--formats") => {
            let line = |f: &Format| {
                let only = if f.can_save() { "" } else { ", to read only" };
                format!("{:<6}{}{only}\n", f.extension(), f.name())
            };
            print((Format::ALL.iter().map(line).collect::<String>() + &notice()).as_bytes())
        }
        [arg, file] if is(arg, "--text") => {
            let opened = read(file)?;
            tell(&opened.losses);
            print(text::of(&opened.document).as_bytes())
        }
        [arg, file, out] if is(arg, "--pictures") => convert(file, out, true),
        [arg, ..] if arg.to_str().is_some_and(|arg| arg.starts_with('-') && arg.len() > 1) => {
            Err(Trouble::Usage)
        }
        [file] => {
            let opened = read(file)?;
            let document = &opened.document;
            let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
            let parts = [
                count(document.sections.len(), "section"),
                count(text::paragraphs(document), "paragraph"),
                count(document.styles.len(), "style"),
                count(document.notes.len(), "note"),
                count(document.pictures.len(), "picture"),
            ];
            print(format!("{}\n{}\n", opened.format.name(), parts.join(", ")).as_bytes())?;
            tell(&opened.losses);
            Ok(())
        }
        [file, out] => convert(file, out, false),
        _ => Err(Trouble::Usage),
    }
}

/// `with_pictures`: those that programs do not show in the new format become others.
fn convert(file: &OsString, out: &OsString, with_pictures: bool) -> Result<(), Trouble> {
    let end = Path::new(out).extension().and_then(|end| end.to_str()).unwrap_or_default();
    let mut formats = Format::ALL.iter().filter(|format| format.can_save());
    let format = formats.find(|format| format.extension().eq_ignore_ascii_case(end));
    let Some(&format) = format else {
        return Err(Trouble::Failed(format!("no format has names that end in “.{end}”; see --formats")));
    };
    let mut opened = read(file)?;
    tell(&opened.losses);
    if with_pictures {
        let shown = format.shown_pictures();
        let losses = convert_pictures(&mut opened.document, shown, &Limits::default());
        tell(&losses.map_err(|e| failed(file, e))?);
    }
    let saved = save(&opened.document, format, &Limits::default()).map_err(|e| failed(out, e))?;
    tell(&saved.losses);
    // Never over a file that is there: it may be the only one.
    let mut to = File::create_new(out).map_err(|e| failed(out, e))?;
    to.write_all(&saved.data).and_then(|()| to.sync_all()).map_err(|e| {
        // Half a document is worse than none.
        let _ = fs::remove_file(out);
        failed(out, e)
    })
}

fn failed(file: &OsString, why: impl std::fmt::Display) -> Trouble {
    Trouble::Failed(format!("{}: {why}", Path::new(file).display()))
}

fn print(text: &[u8]) -> Result<(), Trouble> {
    match io::stdout().lock().write_all(text) {
        // Whoever reads it has had enough.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        done => done.map_err(|e| Trouble::Failed(e.to_string())),
    }
}

fn read(file: &OsString) -> Result<docmeleon::Opened, Trouble> {
    let limits = Limits::default();
    let mut data = Vec::new();
    // No more than could be opened, whatever it is that is read.
    let most = limits.memory;
    let input = File::open(file).map_err(|e| failed(file, e))?;
    input.take(most + 1).read_to_end(&mut data).map_err(|e| failed(file, e))?;
    if data.len() as u64 > most {
        return Err(failed(file, "too large"));
    }
    open(&data, &limits).map_err(|e| failed(file, e))
}

/// Says on the standard error output what was lost.
fn tell(losses: &Losses) {
    for loss in losses.iter() {
        let what = match loss.what {
            What::Damage => "damaged part",
            What::Unknown => "unknown part",
            What::Character => "character",
            What::Font => "font",
            What::Language => "language",
            What::CharacterFormat => "looks of characters",
            What::ParagraphFormat => "looks of a paragraph",
            What::Style => "style",
            What::Info => "title or author",
            What::List => "list",
            What::Description => "description of a picture",
            What::Table => "looks of a table",
            What::Section => "looks of pages",
            What::Header => "header or footer",
            What::Note => "note",
            What::Field => "field",
            What::Picture => "picture",
            What::Object => "drawing or object",
            What::Bookmark => "bookmark",
            What::Comment => "comment",
            What::Revision => "tracked change",
            What::Own => "something of one format only",
            _ => "something",
        };
        let how = match loss.how {
            How::Dropped => "left out",
            How::Replaced => "replaced",
            How::Approximated => "not exactly the same",
        };
        let place = match loss.first {
            Place::Byte(at) => format!("first at byte {at}"),
            Place::Paragraph(n) => format!("first in paragraph {}", n + 1),
            _ => "in the document".to_owned(),
        };
        eprintln!("{what}: {how}, {} ×, {place}", loss.count);
    }
}
