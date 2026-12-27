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
        let made = docmeleon_writenow::File::from_parts(&parts).expect("it fitted before").to_bytes();
        let made = docmeleon_writenow::File::parse(&made).expect("just made");
        let mut again = made.parts(&limits).expect("within the limits");
        let damaged = parts.damaged;
        again.damaged = damaged;
        if parts.styles.is_empty() {
            again.styles.clear();
        }
        let is = if again == parts { "same" } else { "OTHER" };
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
