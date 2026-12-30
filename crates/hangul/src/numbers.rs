//! What numbers look like: Hangul has more ways for them than others, with Korean letters and words.

use docmeleon_text::NumberKind;

/// The letters that count in Korean, as they stand in a syllable: the consonants of 가, 나, 다 and so on.
const LEADS: [u32; 14] = [0, 2, 3, 5, 6, 7, 9, 11, 12, 14, 15, 16, 17, 18];
/// The vowels of those after 하: 거, 너, and then 고, 노.
const VOWELS: [u32; 6] = [0, 4, 8, 13, 18, 20];
const CONSONANTS: [char; 14] =
    ['ㄱ', 'ㄴ', 'ㄷ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅅ', 'ㅇ', 'ㅈ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];
const KOREAN_DIGITS: [char; 10] = ['십', '일', '이', '삼', '사', '오', '육', '칠', '팔', '구'];
const CHINESE_DIGITS: [char; 10] = ['十', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
const KOREAN_STEMS: [char; 10] = ['갑', '을', '병', '정', '무', '기', '경', '신', '임', '계'];
const CHINESE_STEMS: [char; 10] = ['甲', '乙', '丙', '丁', '戊', '己', '庚', '辛', '壬', '癸'];

/// How a number looks, by the count that the format has for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Shape(pub(crate) u8);

impl Shape {
    /// The way of the model that is the same.
    pub(crate) fn kind(self) -> Option<NumberKind> {
        Some(match self.0 {
            0 => NumberKind::Decimal,
            1 => NumberKind::Circled,
            2 => NumberKind::UpperRoman,
            3 => NumberKind::LowerRoman,
            4 => NumberKind::UpperLetter,
            5 => NumberKind::LowerLetter,
            0x80 => NumberKind::Signs,
            _ => return None,
        })
    }

    /// A number as it looks this way; its digits if there is no such sign for it.
    pub(crate) fn show(self, n: u32) -> String {
        let sign = match self.0 {
            1 => circled(n),
            6 => nth(n, 26, 0x24b6),
            7 => nth(n, 26, 0x24d0),
            8 => syllable(n),
            9 => nth(n, 14, 0x326e),
            10 => one_of(&CONSONANTS, n),
            11 => nth(n, 14, 0x3260),
            12 => return in_words(n, &KOREAN_DIGITS),
            13 => return in_words(n, &CHINESE_DIGITS),
            14 => nth(n, 10, 0x3280),
            15 => one_of(&KOREAN_STEMS, n),
            16 => one_of(&CHINESE_STEMS, n),
            _ => return self.kind().unwrap_or_default().show(n, None),
        };
        sign.map_or_else(|| n.to_string(), String::from)
    }
}

/// A number in a circle.
pub(crate) fn circled(n: u32) -> Option<char> {
    match n {
        1..=20 => char::from_u32(0x245f + n),
        21..=35 => char::from_u32(0x323c + n),
        36..=50 => char::from_u32(0x328d + n),
        _ => None,
    }
}

/// One of so many signs that stand after each other.
fn nth(n: u32, count: u32, first: u32) -> Option<char> {
    (1..=count).contains(&n).then(|| char::from_u32(first + n - 1)).flatten()
}

fn one_of(signs: &[char], n: u32) -> Option<char> {
    signs.get(n.checked_sub(1)? as usize).copied()
}

fn syllable(n: u32) -> Option<char> {
    let n = n.checked_sub(1)?;
    let vowel = VOWELS.get(n as usize / LEADS.len())?;
    char::from_u32(0xac00 + (LEADS[n as usize % LEADS.len()] * 21 + vowel) * 28)
}

/// A number below a hundred in words of one sign for each digit and for ten.
fn in_words(n: u32, digits: &[char; 10]) -> String {
    let (tens, ones) = (n / 10, n % 10);
    if !(1..100).contains(&n) {
        return n.to_string();
    }
    let mut words = String::new();
    if tens > 1 {
        words.push(digits[tens as usize]);
    }
    if tens > 0 {
        words.push(digits[0]);
    }
    if ones > 0 {
        words.push(digits[ones as usize]);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn korean_numbers() {
        let show = |shape: u8, numbers: &[u32]| {
            numbers.iter().map(|&n| Shape(shape).show(n)).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(show(0, &[1, 12]), "1 12");
        assert_eq!(show(1, &[1, 20, 21, 35, 36, 50, 51]), "① ⑳ ㉑ ㉟ ㊱ ㊿ 51");
        assert_eq!(show(6, &[1, 26, 27]), "Ⓐ Ⓩ 27");
        assert_eq!(show(7, &[2]), "ⓑ");
        assert_eq!(show(8, &[1, 2, 3, 4, 14, 15, 16, 29, 0, 99]), "가 나 다 라 하 거 너 고 0 99");
        assert_eq!(show(9, &[1, 14]), "㉮ ㉻");
        assert_eq!(show(10, &[1, 14, 15]), "ㄱ ㅎ 15");
        assert_eq!(show(11, &[3]), "㉢");
        assert_eq!(show(12, &[1, 10, 11, 20, 99, 100]), "일 십 십일 이십 구십구 100");
        assert_eq!(show(13, &[4, 32]), "四 三十二");
        assert_eq!(show(14, &[10]), "㊉");
        assert_eq!(show(15, &[1, 10]) + &show(16, &[1, 11]), "갑 계甲 11");
        assert_eq!(show(0x80, &[2]), "†");
        assert_eq!(show(3, &[4]), "iv");
    }
}
