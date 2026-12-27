//! Takes files apart and makes them again of their parts: `parts FILE...`.

fn main() {
    let limits = docmeleon_core::Limits::default();
    for path in std::env::args().skip(1) {
        let data = std::fs::read(&path).expect("a file");
        let Ok(file) = docmeleon_writenow::File::parse(&data) else {
            println!("{path}: not WriteNow");
            continue;
        };
        let parts = file.parts(&limits).expect("within the limits");
        let made = docmeleon_writenow::File::from_parts(&parts, file.version())
            .expect("it fitted before")
            .to_bytes();
        let made = docmeleon_writenow::File::parse(&made).expect("just made");
        let mut again = made.parts(&limits).expect("within the limits");
        let damaged = parts.damaged;
        again.damaged = damaged;
        let is = if again == parts { "same" } else { "OTHER" };
        for (what, was, now) in [
            ("main", &parts.main, &again.main),
            ("bands", &parts.bands, &again.bands),
            ("notes", &parts.notes, &again.notes),
        ] {
            for (n, (was, now)) in
                was.iter().zip(now).enumerate().filter(|(_, (was, now))| was != now).take(1)
            {
                let (was, now) = (format!("{was:?}"), format!("{now:?}"));
                let at = was.bytes().zip(now.bytes()).position(|(a, b)| a != b).unwrap_or(0);
                let show = |s: &str| s.chars().skip(at.saturating_sub(60)).take(240).collect::<String>();
                println!("  {what} {n}:\n    {}\n    {}", show(&was), show(&now));
            }
        }
        if parts.setup != again.setup {
            println!("  {:?}\n  {:?}", parts.setup, again.setup);
        }
        if parts.record != again.record {
            println!("  record {} {}", parts.record.len(), again.record.len());
        }
        if parts.fonts != again.fonts {
            println!("  fonts {:?} {:?}", parts.fonts, again.fonts);
        }
        println!(
            "{path}: {:?}, parts {is}, damaged {damaged}, texts {} {} {}, fonts {}, pictures {}",
            file.version(),
            parts.main.len(),
            parts.bands.len(),
            parts.notes.len(),
            parts.fonts.len(),
            parts.pictures.len()
        );
    }
}
