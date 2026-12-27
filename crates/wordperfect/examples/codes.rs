//! Shows the text of files with its codes, much as WordPerfect's own Reveal Codes does.

use docmeleon_core::Limits;
use docmeleon_wordperfect::{Code, File, codes};

fn main() {
    for path in std::env::args().skip(1) {
        let data = std::fs::read(&path).expect("a file");
        let file = File::parse(&data).expect("WordPerfect 5");
        let parts = file.parts(&Limits::default()).expect("parts");
        println!("== {path}\n-- before the text\n{}\n-- text", show(parts.first_codes()));
        println!("{}", show(&parts.text));
    }
}

/// Where the texts are that a group has in it.
fn inner(group: u8, which: u8, data: &[u8]) -> Option<usize> {
    let at = match (group, which) {
        (0xd5, _) => 18,
        (0xd6, 0) => 4 + 2 * (usize::from(*data.get(3)?) + 1) + 9,
        (0xd6, 1) => 7,
        (0xd8, 1) => 17,
        (0xd8, 2) => 2,
        (0xd9, 2) => 3,
        (0xda, 0..=4) => 117,
        _ => return None,
    };
    (at <= data.len()).then_some(at)
}

fn show(text: &[u8]) -> String {
    let mut out = String::new();
    for (_, code) in codes(text) {
        match code {
            Code::Letters(letters) => out.push_str(&String::from_utf8_lossy(letters)),
            Code::Single(0x0a) => out.push_str("[HRt]\n"),
            Code::Single(0x0d) => out.push_str("[SRt]\n"),
            Code::Single(0x0b) => out.push_str("[SPg]\n"),
            Code::Single(0x0c) => out.push_str("[HPg]\n"),
            Code::Single(0x8c) => out.push_str("[HRt-SPg]\n"),
            Code::Single(byte) => out.push_str(&format!("[{byte:02x}]")),
            Code::Stray(byte) => out.push_str(&format!("[?{byte:02x}]")),
            Code::Fixed(0xc0, data) => out.push_str(&format!("{{{},{}}}", data[1], data[0])),
            Code::Fixed(code, data) => {
                let words: Vec<_> = data[1..]
                    .chunks(2)
                    .filter(|b| b.len() == 2)
                    .map(|b| u16::from_le_bytes([b[0], b[1]]))
                    .collect();
                out.push_str(&match code {
                    0xc3 => format!("[+{}]", data[0]),
                    0xc4 => format!("[-{}]", data[0]),
                    0xc6 => format!("[c6 {data:?}]"),
                    _ => format!("[{code:02x} {:02x} {words:?}]", data[0]),
                });
            }
            Code::Group(group, which, data) => {
                let inner = inner(group, which, data);
                let head = &data[..inner.unwrap_or(data.len())];
                let hex: Vec<_> = head.iter().take(120).map(|byte| format!("{byte:02x}")).collect();
                out.push_str(&format!("[{group:02x}.{which} {} {}", data.len(), hex.join("")));
                if let Some(at) = inner {
                    out.push_str(&format!(" «{}»", show(&data[at..])));
                }
                out.push(']');
            }
        }
    }
    out
}
