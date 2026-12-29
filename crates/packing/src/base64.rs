//! Bytes as text: three of them in four letters.

/// The bytes that a text stands for. Signs that belong to no byte, such as the ends of lines, are passed over.
pub fn decode(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for b in text.bytes() {
        let six = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = bits << 6 | u32::from(six);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_bytes() {
        assert_eq!(decode("aGVs\n bG8="), b"hello");
        assert_eq!(decode("+/+/"), [0xfb, 0xff, 0xbf]);
        assert_eq!(decode("=="), b"");
    }
}
