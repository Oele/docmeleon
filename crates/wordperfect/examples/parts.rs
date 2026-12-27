//! Shows the parts of files, and says of each whether a file made of its parts has the same ones.

use docmeleon_core::Limits;
use docmeleon_wordperfect::{Code, File, codes};

fn main() {
    let limits = Limits::default();
    let is_long = std::env::var_os("LONG").is_some();
    for path in std::env::args().skip(1) {
        let data = std::fs::read(&path).expect("a file");
        let file = match File::parse(&data) {
            Ok(file) => file,
            Err(error) => {
                println!("{path}: {error}");
                continue;
            }
        };
        let parts = file.parts(&limits).expect("parts");
        let again = File::from_parts(&parts, file.version()).expect("a file");
        let is_same = again.parts(&limits).is_ok_and(|again| again == parts);
        let mut text = Vec::new();
        let mut stray = 0;
        for (_, code) in codes(&parts.text) {
            assert!(code.put(&mut text));
            stray += u32::from(matches!(code, Code::Stray(_)));
        }
        let is_whole = text == parts.text[..];
        println!(
            "{path}: {:?} {} packets {} pictures {} damaged {stray} stray, parts {is_same} text {is_whole}",
            file.version(),
            parts.packets.len(),
            parts.pictures.len(),
            parts.damaged
        );
        if is_long {
            println!("  {:?}", parts.summary());
            parts.fonts(file.version()).iter().for_each(|font| println!("  {:?}", font));
            parts.styles().for_each(|style| println!("  {} {:x}", style.name.escape_ascii(), style.kind));
        }
    }
}
