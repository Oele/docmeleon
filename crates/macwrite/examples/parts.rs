//! Says for each file named what is in it, and whether what this library writes has the same in it.

use docmeleon_core::Limits;
use docmeleon_macwrite::{Content, File, open, save};
use docmeleon_testing::look;

fn main() {
    let limits = Limits::default();
    for path in std::env::args().skip(1) {
        let data = std::fs::read(&path).expect("a file");
        let Ok(file) = File::parse(&data) else {
            println!("{path}: not MacWrite");
            continue;
        };
        assert_eq!(file.to_bytes(), data);
        let parts = file.parts(&limits).expect("within the limits");
        let made = File::from_parts(&parts).expect("it fitted before").to_bytes();
        let made = File::parse(&made).expect("just made");
        let mut again = made.parts(&limits).expect("within the limits");
        again.damaged = parts.damaged;
        let (document, read) = open(&data, &limits).expect("within the limits");
        let (written, lost) = save(&document, &limits).expect("it fitted before");
        let (back, reread) = open(&written, &limits).expect("just made");
        let lines = |document| look(document, &Default::default(), &Default::default());
        let (was, is) = (lines(&document), lines(&back));
        let count =
            |f: fn(&Content<'_>) -> bool| parts.main.items.iter().filter(|item| f(&item.content)).count();
        println!(
            "{path}: {:?}, parts {}, document {}, rulers {} texts {} pictures {} breaks {}",
            file.version(),
            if again == parts { "same" } else { "OTHER" },
            if was == is { "same" } else { "OTHER" },
            count(|c| matches!(c, Content::Ruler(_))),
            count(|c| matches!(c, Content::Text(_))),
            count(|c| matches!(c, Content::Picture(_))),
            count(|c| matches!(c, Content::PageBreak)),
        );
        for (name, losses) in [("read", read), ("written", lost), ("read again", reread)] {
            losses.iter().for_each(|loss| println!("  {name}: {loss:?}"));
        }
        if let Some(at) = was.iter().zip(&is).position(|(was, is)| was != is) {
            println!("  was {}\n  is  {}", was[at], is[at]);
        }
    }
}
