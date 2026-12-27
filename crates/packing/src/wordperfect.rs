//! WordPerfect's own characters: the number of a set (0 to 14) and a number in that set, which is how its documents store all that
//! is not ASCII.
//!
//! Version 6 gave many characters another number than versions 5.0 and 5.1, so a [`Version`] goes with each question. A text is
//! one code of Unicode where it has one for the character, otherwise a letter with combining marks. Some characters share a text,
//! such as a brace and the same brace in a larger size; [`first`] then gives the plain one.
//!
//! - An accent that stands loose is its spacing form, or a no-break space with the mark on it; [`combining`] gives the mark alone.
//!   Vowel signs of Hebrew and Arabic are the marks themselves, for they follow their letter in a text.
//! - A letter of Arabic in the shape that it has alone is the plain letter. The other shapes are Unicode's presentation forms,
//!   which a compatibility normalisation (NFKC) turns into plain letters.

use std::sync::LazyLock;

/// The versions of WordPerfect that differ in their characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Version {
    /// WordPerfect 5.0.
    Five0,
    /// WordPerfect 5.1: the same numbers as 5.0, and more of them.
    Five1,
    /// WordPerfect 6 and later.
    Six,
}

/// The text of a character. `None` where the version has no such character, where Unicode has none for it, and for set 12, which
/// users fill themselves. The characters that 5.1 added are known for 5.0 too.
pub fn text_of(set: u8, number: u8, version: Version) -> Option<&'static str> {
    let six = version == Version::Six;
    match (set, number) {
        (0, _) => return ASCII.get(usize::from(number).checked_sub(32)?..=usize::from(number) - 32),
        (1, 24) if !six => return Some("ı"),
        // In version 6 the euro took the place of this letter in a circle.
        (4, 72) if !six => return Some("Ⓤ"),
        (10, 207) if six => return Some(" "),
        _ => {}
    }
    let (set, number) = (usize::from(set), usize::from(number));
    let all = *SIX.get(set)?;
    let text = match FIVE[set] {
        (same, own) if !six && number >= same => own.get(number - same),
        _ => all.get(number),
    };
    text.copied().filter(|text| *text != "_")
}

/// The combining mark of an accent that stands loose, to put behind a letter; for some accents of Greek two or three marks.
pub fn combining(set: u8, number: u8, version: Version) -> Option<&'static str> {
    let text = text_of(set, number, version)?;
    if let Some(marks) = text.strip_prefix('\u{a0}') {
        return Some(marks);
    }
    if text.chars().all(is_point) {
        return Some(text);
    }
    LOOSE.iter().find(|(loose, _)| set != 0 && *loose == text).map(|(_, marks)| *marks)
}

/// The character that a text starts with, as set and number, and how many bytes of the text it takes: the longest that fits, of
/// those that the version has. Accents may be part of their letter or follow it as combining marks. A mark that belongs to no
/// letter of WordPerfect's gives the loose accent. `None` for a character that WordPerfect does not have, for control characters
/// and for an empty text.
pub fn first(text: &str, version: Version) -> Option<(u8, u8, usize)> {
    if let [byte @ b' '..=b'~', rest @ ..] = text.as_bytes()
        && rest.first().is_none_or(u8::is_ascii)
    {
        return Some((0, *byte, 1));
    }
    let sorted = &SORTED[usize::from(version == Version::Six)];
    let mut found = None;
    let mut start = ['\0'; LONGEST];
    let mut length = 0;
    let mut goes_on = true;
    for (at, c) in text.char_indices() {
        let end = at + c.len_utf8();
        let c = SAME.iter().find(|(old, _)| *old == c).map_or(c, |(_, new)| *new);
        match start[..length].last().and_then(|&letter| with_mark(letter, c)) {
            Some(whole) => start[length - 1] = whole,
            None if !goes_on || length == LONGEST => break,
            None => {
                start[length] = c;
                length += 1;
            }
        }
        let start = start[..length].iter().copied();
        let from = sorted.partition_point(|one| one.text.chars().lt(start.clone()));
        let fitting = &sorted[from..];
        let mut same = fitting.iter().take_while(|one| one.text.chars().eq(start.clone()));
        if let Some(one) = same.find(|one| one.is_in(version)) {
            found = Some((one.set, one.number, end));
        }
        goes_on = fitting.first().is_some_and(|one| one.text.chars().take(length).eq(start));
    }
    // Version 5 has this letter of Hebrew with a dot only, and most texts have it without.
    found.or_else(|| (version < Version::Six && text.starts_with('ש')).then_some((9, 25, 'ש'.len_utf8())))
}

/// A character by its text, or an accent by its combining mark, for [`first`] to find.
#[derive(Clone, Copy)]
struct Known {
    text: &'static str,
    set: u8,
    number: u8,
}

impl Known {
    fn is_in(self, version: Version) -> bool {
        version > Version::Five0 || self.number < IN_5_0[usize::from(self.set)]
    }

    /// Of the characters with one text the lowest is taken: the sets for plain text come before those of pictures and sizes.
    fn rank(self) -> (u8, u8) {
        let rank = match (self.set, self.number) {
            // The apostrophes beside a letter, one of two telephones, a P named after Weierstrass, one of two letters Є.
            (1, 11 | 13) | (5, 30) | (6, 108) | (10, 76 | 77) => 15,
            (set, _) => RANKS[usize::from(set)],
        };
        (rank, self.number)
    }
}

/// The place of each set when characters of several sets have the same text.
const RANKS: [u8; SETS] = [0, 1, 10, 12, 2, 9, 3, 13, 4, 6, 5, 11, 14, 7, 8];

/// Room for all characters of a version and the marks of its accents.
const ROOM: usize = 2560;

/// The characters of version 5 and those of version 6, by text and then by rank. Sorted at the first use.
static SORTED: [LazyLock<[Known; ROOM]>; 2] =
    [LazyLock::new(|| sorted(Version::Five1)), LazyLock::new(|| sorted(Version::Six))];

fn sorted(version: Version) -> [Known; ROOM] {
    let numbers = (0..SETS as u8).flat_map(|set| (0..=255).map(move |number| (set, number)));
    let mut known = numbers.flat_map(|(set, number)| {
        let texts = [text_of(set, number, version), combining(set, number, version)];
        texts.into_iter().flatten().map(move |text| Known { text, set, number })
    });
    // What stays empty comes first.
    let mut all = [Known { text: "", set: 0, number: 0 }; ROOM];
    all.iter_mut().zip(&mut known).for_each(|(place, one)| *place = one);
    assert!(known.next().is_none());
    all.sort_unstable_by_key(|one| (one.text, one.rank()));
    all
}

/// A letter and a mark as one code of Unicode, for the letters that the tables below have and those on the way to them.
fn with_mark(letter: char, mark: char) -> Option<char> {
    MARKED.iter().filter(|(one, ..)| *one == mark).find_map(|(_, letters, whole)| {
        letters.chars().zip(whole.chars()).find(|(one, _)| *one == letter).map(|(_, whole)| whole)
    })
}

/// The points and accents of Hebrew and the vowel signs of Arabic.
fn is_point(c: char) -> bool {
    matches!(c, '\u{591}'..='\u{5bd}' | '\u{5bf}' | '\u{5c4}' | '\u{fb1e}' | '\u{64b}'..='\u{655}' | '\u{65a}')
}

/// The words of a text that is written out below, for a table. The number of them has to be right.
const fn words<const N: usize>(text: &'static str) -> [&'static str; N] {
    let mut all = [""; N];
    let mut rest = text.as_bytes().trim_ascii();
    let mut count = 0;
    while !rest.is_empty() {
        let mut end = 0;
        while end < rest.len() && !rest[end].is_ascii_whitespace() {
            end += 1;
        }
        let (word, after) = rest.split_at(end);
        all[count] = match str::from_utf8(word) {
            Ok(word) => word,
            Err(_) => panic!("cut inside a character"),
        };
        rest = after.trim_ascii_start();
        count += 1;
    }
    assert!(count == N);
    all
}

/// The number of sets, with set 0 and the user's own set 12.
const SETS: usize = 15;

/// The most codes that the text of a character has.
const LONGEST: usize = 4;

/// The end of each set in version 5.0, where 5.1 went on in some.
const IN_5_0: [u8; SETS] = [127, 234, 28, 88, 79, 35, 219, 223, 207, 44, 102, 100, 0, 0, 0];

/// The sets of version 6 and later. In these tables `_` is a character that Unicode does not have.
const SIX: [&[&str]; SETS] = [
    &[],
    &INTERNATIONAL,
    &PHONETIC,
    &BOXES,
    &TYPOGRAPHIC,
    &ICONIC,
    &MATH,
    &MATH_PIECES,
    &GREEK,
    &HEBREW,
    &CYRILLIC,
    &KANA,
    &[],
    &ARABIC,
    &ARABIC_MORE,
];

/// The sets of version 5: how many numbers from 0 on are as in version 6, and those that follow.
const FIVE: [(usize, &[&str]); SETS] = [
    (0, &[]),
    (234, &[]),
    (0, &PHONETIC_5),
    (88, &[]),
    (85, &[]),
    (0, &ICONIC_5),
    (235, &[]),
    (229, &[]),
    (52, &GREEK_5),
    (25, &HEBREW_5),
    (66, &CYRILLIC_5),
    (0, &KANA_5),
    (0, &[]),
    (0, &[]),
    (0, &[]),
];

/// Set 0, from 32 on.
const ASCII: &str =
    " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";

/// Set 1: the accents, and letters with accents of many languages. Twenty to a row.
const INTERNATIONAL: [&str; 242] = words(
    "
    ` · ˜ ˆ \u{a0}\u{335} \u{a0}\u{338} ´ ¨ ¯ \u{a0}\u{313} \u{a0}\u{315} ʼ \u{a0}\u{326} ʼ ˚ ˙ ˝ ¸ ˛ ˇ
    \u{a0}\u{337} ‾ ˘ ß ĸ ȷ Á á Â â Ä ä À à Å å Æ æ Ç ç
    É é Ê ê Ë ë È è Í í Î î Ï ï Ì ì Ñ ñ Ó ó
    Ô ô Ö ö Ò ò Ú ú Û û Ü ü Ù ù Ÿ ÿ Ã ã Đ đ
    Ø ø Õ õ Ý ý Ð ð Þ þ Ă ă Ā ā Ą ą Ć ć Č č
    Ĉ ĉ Ċ ċ Ď ď Ě ě Ė ė Ē ē Ę ę Ǵ ǵ Ğ ğ Ǧ ǧ
    Ģ ģ Ĝ ĝ Ġ ġ Ĥ ĥ Ħ ħ İ i Ī ī Į į Ĩ ĩ Ĳ ĳ
    Ĵ ĵ Ķ ķ Ĺ ĺ Ľ ľ Ļ ļ Ŀ ŀ Ł ł Ń ń ʼN ŉ Ň ň
    Ņ ņ Ő ő Ō ō Œ œ Ŕ ŕ Ř ř Ŗ ŗ Ś ś Š š Ş ş
    Ŝ ŝ Ť ť Ţ ţ Ŧ ŧ Ŭ ŭ Ű ű Ū ū Ų ų Ů ů Ũ ũ
    Ŵ ŵ Ŷ ŷ Ź ź Ž ž Ż ż Ŋ ŋ D\u{304} d\u{304} L\u{304} l\u{304} N\u{304} n\u{304} R\u{300} r\u{300}
    S\u{304} s\u{304} T\u{304} t\u{304} Y\u{306} y\u{306} Ỳ ỳ Ď ď Ơ ơ Ư ư Ĕ ĕ Ĭ ĭ I ı
    Ŏ ŏ
",
);

/// Set 2: the letters and marks of phonetics. Twenty to a row.
const PHONETIC: [&str; 145] = words(
    "
    ʹ ʺ ʻ _ ʽ ʼ _ ʾ ʿ \u{a0}\u{310} ː ˑ ˘ \u{a0}\u{32e} \u{a0}\u{329} ˈ ˌ ˉ ˊ ˋ
    ˍ ˎ ˏ ˆ ˇ ˜ ˳ ˚ ꞈ ˬ \u{a0}\u{323} ¨ \u{a0}\u{324} \u{a0}\u{31c} ˔ ˕ ˖ ˗ \u{a0}\u{321} \u{a0}\u{322}
    \u{a0}\u{32a} \u{a0}\u{32b} ˒ ˓ ‾ \u{a0}\u{332} ˍ ‗ ⸯ ˛ ¸ \u{a0}\u{31b} \u{a0}\u{30d} ʰ ʶ ɐ ɑ ɒ ɓ ʙ
    ɔ ɕ ʗ ɖ ɗ ɘ ə ɚ ɛ ɜ ɝ ʚ ɞ ɟ ɸ ɡ ɠ ɢ ʛ ɣ
    ɤ ɥ ɦ ɧ ʜ ɨ ɪ ɩ ʝ ʞ ɫ ɬ ɭ ʟ ɮ ʎ ɯ ɰ ɱ ɲ
    ɳ ɴ ɶ ɷ ʠ ɹ ɺ ɻ ɼ ɽ ɾ ɿ ʀ ʁ ʂ ʃ ʄ ʅ ʆ ʇ
    ʈ θ ʉ ʊ ʌ ʋ ʍ χ ʏ ʐ ʑ ʒ ʓ ʔ ʕ ʖ ʡ ʢ ʘ ʣ
    ʤ ʥ ʦ ʧ ʨ
",
);

/// Set 3: shades, blocks and lines for boxes. Unicode does not have the 36 pieces after these, with a single and a
/// double half. Twenty to a row.
const BOXES: [&str; 52] = words(
    "
    ░ ▒ ▓ █ ▌ ▀ ▐ ▄ ─ │ ┌ ┐ ┘ └ ├ ┬ ┤ ┴ ┼ ═
    ║ ╔ ╗ ╝ ╚ ╠ ╦ ╣ ╩ ╬ ╒ ╕ ╛ ╘ ╓ ╖ ╜ ╙ ╞ ╥
    ╡ ╨ ╟ ╤ ╢ ╧ ╫ ╪ ╴ ╵ ╶ ╷
",
);

/// Set 4: bullets, quotes, dashes, money, fractions. Twenty to a row.
const TYPOGRAPHIC: [&str; 102] = words(
    "
    • ○ ■ ∙ ⁎ ¶ § ¡ ¿ « » £ ¥ ₧ ƒ ª º ½ ¼ ¢
    ² ⁿ ® © ¤ ¾ ³ ‛ ’ ‘ ‟ ” “ – — ‹ › ◯ ⬜ †
    ‡ ™ ℠ ℞ ● ◦ ⬛ ▪ □ ▫ ‒ ﬀ ﬃ ﬄ ﬁ ﬂ … $ ₣ ₢
    ₠ ₤ ‚ „ ⅓ ⅔ ⅛ ⅜ ⅝ ⅞ Ⓜ Ⓟ € ℅ ℆ ‰ № — ¹ ␉
    ␌ ␍ ␊ ␤ ␋ ♻ ₩ ₦ ₨ 🅫 🅪 ⏵ ⏹ ⏸ ⏴ ⏩ ⏺ ⏮ ⏭ ⏏
    𝄞 𝄢
",
);

/// Set 5: pictures; from 33 on the ornaments of Zapf Dingbats, and arrows to the left that Unicode has only in part.
/// Twenty to a row.
const ICONIC: [&str; 255] = words(
    "
    ♡ ♢ ♧ ♤ ♂ ♀ ☼ ☺ ☻ ♪ ♬ ▬ ⌂ ‼ √ ↨ ⌐ ⌙ ◘ ◙
    ↵ ℄ ☜ ␣ ☐ ☒ ☹ ♯ ♭ ♮ ☎ ⌚ ⌛ ✁ ✂ ✃ ✄ ☎ ✆ ✇
    ✈ ✉ ☛ ☞ ✌ ✍ ✎ ✏ ✐ ✑ ✒ ✓ ✔ ✕ ✖ ✗ ✘ ✙ ✚ ✛
    ✜ ✝ ✞ ✟ ✠ ✡ ✢ ✣ ✤ ✥ ✦ ✧ ★ ✩ ✪ ✫ ✬ ✭ ✮ ✯
    ✰ ✱ ✲ ✳ ✴ ✵ ✶ ✷ ✸ ✹ ✺ ✻ ✼ ✽ ✾ ✿ ❀ ❁ ❂ ❃
    ❄ ❅ ❆ ❇ ❈ ❉ ❊ ❋ ● ❍ ■ ❏ ❐ ❑ ❒ ▲ ▼ ◆ ❖ ◗
    ❘ ❙ ❚ ❛ ❜ ❝ ❞ 🙶 🙷 ❴ ❵ ❨ ❩ ❮ ❯ [ ] _ _ _
    _ _ _ _ ← _ _ _ 🢦 _ ⇨ ⇦ 🢂 🢀 _ _ _ _ ◖ 🗢
    ¶ ❡ ❢ ❣ ❤ ❥ ❦ ❧ ♣ ♦ ♥ ♠ ① ② ③ ④ ⑤ ⑥ ⑦ ⑧
    ⑨ ⑩ ❶ ❷ ❸ ❹ ❺ ❻ ❼ ❽ ❾ ❿ ➀ ➁ ➂ ➃ ➄ ➅ ➆ ➇
    ➈ ➉ ➊ ➋ ➌ ➍ ➎ ➏ ➐ ➑ ➒ ➓ ➔ → ↔ ↕ ➘ ➙ ➚ ➛
    ➜ ➝ ➞ ➟ ➠ ➡ ➢ ➣ ➤ ➥ ➦ ➧ ➨ ➩ ➪ ➫ ➬ ➭ ➮ ➯
    _ ➱ ➲ ➳ ➴ ➵ ➶ ➷ ➸ ➹ ➺ ➻ ➼ ➽ ➾
",
);

/// Set 6: signs of mathematics. Twenty to a row.
const MATH: [&str; 238] = words(
    "
    − ± ≤ ≥ ∝ \u{a0}\u{338} ⁄ ∖ ÷ ∣ ⟨ ⟩ ∼ ≈ ≡ ∈ ∩ ∥ ∑ ∞
    ¬ → ← ↑ ↓ ↔ ↕ ► ◄ ▲ ▼ ⋅ · ∘ ∙ \u{212b} ° µ ⁻ ×
    ∫ ∏ ∓ ∇ ∂ ′ ″ \u{a0}\u{20d7} ℯ ℓ ℏ ℑ ℜ ℘ ⇄ ⇆ ⇒ ⇐ ⇑ ⇓
    ⇔ ⇕ ↗ ↘ ↖ ↙ ∪ ⊂ ⊃ ⊆ ⊇ ∋ ∅ ⌈ ⌉ ⌊ ⌋ ≪ ≫ ∠
    ⊗ ⊕ ⊖ ⨸ ⊙ ∧ ∨ ⊻ ⊤ ⊥ ⌒ ⊢ ⊣ □ ■ ◊ ⧫ ⟦ ⟧ ≠
    ≢ ∵ ∴ ∷ ∮ ℒ ℭ ℨ 𝒫 ○ ⧋ ⋄ ⋆ ‴ ∐ ≃ ≅ ≺ ≼ ≻
    ≽ ∃ ∀ ⋘ ⋙ ⊎ ⊊ ⊋ ⊓ ⊔ ⊏ ⊑ ⋤ ⊐ ⊒ ⋥ △ ▽ ◃ ▹
    ⋈ ⌣ ⌢ ◯ ↝ ↩ ↪ ↦ ↼ ↽ ⇀ ⇁ ⇌ ⇋ ↿ ↾ ⇃ ⇂ ⇉ ⇇
    ⋓ ⋒ ⋐ ⋑ ⊚ ⊛ ⊝ ℧ ∡ ∢ ◁ ▷ ▵ ▿ ∔ ≝ ≒ ≓ ≎ ≍
    ⊨ ≙ ≬ ≀ ★ ≮ ≰ ≯ ≱ ≁ ≄ ≇ ≉ ⊀ ⋠ ⊁ ⋡ ⊄ ⊅ ⊈
    ⊉ ⊏\u{338} ⊐\u{338} ⋢ ⋣ ∦ ∤ ≭ ∄ ∉ ≎\u{338} ℰ ℱ ℂ 𝕀 ℕ ℝ ≟ ⦜ ϶
    ⋯ … ⋮ ⋱ \u{a0}\u{20db} \u{a0}\u{20e1} + − = ∗ ′ ″ ‴ ℋ 𝒫 ≲ ≳ x\u{304}
",
);

/// Set 7: large signs of mathematics, which are the plain ones here, and pieces to build them of, as far as Unicode
/// has these. Twenty to a row.
const MATH_PIECES: [&str; 225] = words(
    "
    ⌠ ⌡ ⎮ ⎯ √ _ ∑ ∏ ∐ ∫ ∮ ∣ ∣ ∣ ∣ ⏐ ‖ ‖ ‖ ‖
    ‖ { { { { ⎧ ⎨ ⎩ ⎪ } } } } ⎫ ⎬ ⎭ ⎪ ⌊ ⌊ ⌊
    ⌊ ⎣ ⎢ ⌋ ⌋ ⌋ ⌋ ⎦ ⎥ ⌈ ⌈ ⌈ ⌈ ⎡ ⎢ ⌉ ⌉ ⌉ ⌉ ⎤
    ⎥ ⋃ ⋂ _ _ _ _ _ _ _ _ _ _ ∑ ∏ ∐ ∫ ∮ √ √
    √ √ ⎷ _ _ → ← ⎯ _ _ _ ⇒ ⇐ _ ↑ ↓ ⏐ ⇑ ⇓ _
    ( ( ( ( ⎛ ⎝ ⎜ ) ) ) ) ⎞ ⎠ ⎟ [ [ [ [ ⎡ ⎣
    ⎢ ] ] ] ] ⎤ ⎦ ⎥ ⟨ ⟨ ⟨ ⟨ ⟩ ⟩ ⟩ ⟩ ⁄ ⁄ ⁄ ⁄
    ∖ ∖ ∖ ∖ ⋃ ⋂ ⨄ ⨄ ⨆ ⨆ ⋀ ⋀ ⋁ ⋁ ⨂ ⨂ ⨁ ⨁ ⨀ ⨀
    _ _ _ _ _ _ _ _ ˆ ˆ ˆ ˜ ˜ ˜ ⌒ ⌒ ⌒ ‾ ‾ ‾
    ⊖ ⊖ ⨸ ⨸ ⟦ ⟦ ⟦ ⟦ _ _ _ ⟧ ⟧ ⟧ ⟧ _ _ _ ⇀ ⇁
    ↼ ↽ ⎯ _ _ _ _ _ ⇉ ⇇ _ _ _ _ _ _ ↾ ↿ ⇂ ⇃
    ⏐ ⨅ ⨅ _ ⟌
",
);

/// Set 8: Greek. Ten to a row.
const GREEK: [&str; 219] = words(
    "
    Α α Β β Β ϐ Γ γ Δ δ
    Ε ε Ζ ζ Η η Θ θ Ι ι
    Κ κ Λ λ Μ μ Ν ν Ξ ξ
    Ο ο Π π Ρ ρ Σ σ Σ ς
    Τ τ Υ υ Φ φ Χ χ Ψ ψ
    Ω ω Ά ά Έ έ Ή ή Ί ί
    Ϊ ϊ Ό ό Ύ ύ Ϋ ϋ Ώ ώ
    ϵ ϑ ϰ ϖ ϱ ϲ ϒ ϕ ω \u{37e}
    \u{387} \u{374} ͵ ΄ ¨ ΅ ῭ \u{1fef} ῀ ᾿
    ῾ ͺ ῎ ῞ ῍ ῝ ῏ ῟ \u{a0}\u{301}\u{345} \u{a0}\u{300}\u{345}
    \u{a0}\u{342}\u{345} \u{a0}\u{313}\u{345} \u{a0}\u{314}\u{345} \u{a0}\u{313}\u{301}\u{345}
        \u{a0}\u{314}\u{301}\u{345} \u{a0}\u{313}\u{300}\u{345} \u{a0}\u{314}\u{300}\u{345}
        \u{a0}\u{313}\u{342}\u{345} \u{a0}\u{314}\u{342}\u{345} ὰ
    ᾶ ᾳ ᾴ ᾲ ᾷ ἀ ἄ ἂ ἆ ᾀ
    ᾄ ᾂ ᾆ ἁ ἅ ἃ ἇ ᾁ ᾅ ᾃ
    ᾇ ὲ ἐ ἔ ἒ ἑ ἕ ἓ ὴ ῆ
    ῃ ῄ ῂ ῇ ἠ ἤ ἢ ἦ ᾐ ᾔ
    ᾒ ᾖ ἡ ἥ ἣ ἧ ᾑ ᾕ ᾓ ᾗ
    ὶ ῖ ΐ ῒ ἰ ἴ ἲ ἶ ἱ ἵ
    ἳ ἷ ὸ ὀ ὄ ὂ ὁ ὅ ὃ ῤ
    ῥ ὺ ῦ ΰ ῢ ὐ ὔ ὒ ὖ ὑ
    ὕ ὓ ὗ ὼ ῶ ῳ ῴ ῲ ῷ ὠ
    ὤ ὢ ὦ ᾠ ᾤ ᾢ ᾦ ὡ ὥ ὣ
    ὧ ᾡ ᾥ ᾣ ᾧ ϛ ϝ ϙ ϡ
",
);

/// Set 9: Hebrew, with points and accents. Ten to a row.
const HEBREW: [&str; 119] = words(
    "
    א ב ג ד ה ו ז ח ט י
    ך כ ל ם מ ן נ ס ע ף
    פ ץ צ ק ר ש ת ־ ׀ ׃
    ׳ ״ \u{5b0} \u{5b1} \u{5b2} \u{5b3} \u{5b4} \u{5b5} \u{5b6} \u{5b7}
    \u{5b8} \u{5b9} \u{5b9} \u{5bb} \u{5bc} \u{5bd} \u{5bf} \u{5b7} \u{fb1e} װ
    ױ ײ \u{fb1f} \u{591} \u{596} \u{5ad} \u{5a4} \u{59a} \u{59b} \u{5a3}
    \u{5a5} \u{5a6} \u{5a7} \u{5aa} \u{592} \u{593} \u{594} \u{595} \u{597} \u{598}
    \u{599} \u{5a8} \u{59c} \u{59d} \u{59e} \u{5a1} \u{5a9} \u{5a0} \u{59f} \u{5ab}
    \u{5ac} \u{5af} \u{5c4} \u{5aa} \u{fb30} \u{fb31} \u{fb4c} \u{fb32} \u{fb33} \u{fb34}
    \u{fb35} \u{fb4b} \u{fb36} ח\u{5bc} \u{fb38} \u{fb39} \u{fb1d} \u{fb3b} \u{fb3a} ך\u{5b0}
    ך\u{5b5} ך\u{5b6} ך\u{5b7} ך\u{5b8} ך\u{5b8}\u{5bc} \u{fb3c} \u{fb3e} \u{fb40} ן\u{5b8} \u{fb41}
    \u{fb44} \u{fb4e} \u{fb46} \u{fb47} \u{fb2b} \u{fb2d} \u{fb2a} \u{fb2c} \u{fb4a}
",
);

/// Set 10: Cyrillic, and from 210 on Georgian. Ten to a row.
const CYRILLIC: [&str; 250] = words(
    "
    А а Б б В в Г г Д д
    Е е Ё ё Ж ж З з И и
    Й й К к Л л М м Н н
    О о П п Р р С с Т т
    У у Ф ф Х х Ц ц Ч ч
    Ш ш Щ щ Ъ ъ Ы ы Ь ь
    Э э Ю ю Я я Ә ә Ѓ ѓ
    Ґ ґ Ғ ғ Ђ ђ Є є Є є
    Җ җ Ѕ ѕ Ꙁ ꙁ Ӣ ӣ І і
    Ї ї _ _ Ј ј Ќ ќ Қ қ
    К\u{328} к\u{328} Ҝ ҝ Љ љ Ң ң Њ њ
    Ѻ ѻ Ѡ ѡ Ћ ћ Ў ў Ӯ ӯ
    Ү ү Ұ ұ Ꙋ ꙋ Ҳ ҳ Х\u{328} х\u{328}
    Һ һ Ѽ ѽ Џ џ Ҷ ҷ Ҹ ҹ
    Щ щ Ѣ ѣ Ѫ ѫ Ѧ ѧ Ѯ ѯ
    Ѱ ѱ Ѳ ѳ Ѵ ѵ А\u{301} а\u{301} Е\u{301} е\u{301}
    Є\u{301} є\u{301} И\u{301} и\u{301} І\u{301} і\u{301} Ї\u{301} ї\u{301} О\u{301} о\u{301}
    У\u{301} у\u{301} Ы\u{301} ы\u{301} Э\u{301} э\u{301} Ю\u{301} ю\u{301} Я\u{301} я\u{301}
    А\u{300} а\u{300} Ѐ ѐ Ё\u{300} ё\u{300} І\u{300} і\u{300} О\u{300} о\u{300}
    У\u{300} у\u{300} Ы\u{300} ы\u{300} Э\u{300} э\u{300} Ю\u{300} ю\u{300} Я\u{300} я\u{300}
    ´ ` ¨ ˘ _ ˛ ¯ _ ” “
    ა ბ გ დ ე ვ ზ ჱ თ ი
    კ ლ მ ნ ჲ ო პ ჟ რ ს
    ტ უ ჳ ფ ქ ღ ყ შ ჩ ც
    ძ წ ჭ ხ ჴ ჯ ჰ ჵ ჶ უ\u{302}
",
);

/// Set 11: half-width katakana, in the order of the Japanese standard JIS X 0201. Twenty to a row.
const KANA: [&str; 63] = words(
    "
    ｡ ｢ ｣ ､ ･ ｦ ｧ ｨ ｩ ｪ ｫ ｬ ｭ ｮ ｯ ｰ ｱ ｲ ｳ ｴ
    ｵ ｶ ｷ ｸ ｹ ｺ ｻ ｼ ｽ ｾ ｿ ﾀ ﾁ ﾂ ﾃ ﾄ ﾅ ﾆ ﾇ ﾈ
    ﾉ ﾊ ﾋ ﾌ ﾍ ﾎ ﾏ ﾐ ﾑ ﾒ ﾓ ﾔ ﾕ ﾖ ﾗ ﾘ ﾙ ﾚ ﾛ ﾜ
    ﾝ ﾞ ﾟ
",
);

/// Set 13: Arabic, each letter alone, at the start, in the middle and at the end of a word. Ten to a row.
const ARABIC: [&str; 196] = words(
    "
    _ _ _ _ _ _ _ _ _ _
    \u{64e} ﹷ \u{64f} ﹹ \u{650} ﹻ \u{64b} \u{64c} \u{64c} \u{64d}
    \u{652} ﹿ \u{651} ﹽ \u{64e}\u{651} ﳲ \u{64f}\u{651} ﳳ \u{650}\u{651} ﳴ
    \u{64b}\u{651} \u{64c}\u{651} \u{64c}\u{651} \u{64d}\u{651} \u{653} ـ\u{670} \u{654} ﯂ ، :
    ؟ ٭ ٪ « » ( ) ١ ٢ ٣
    ٤ ٥ ٦ ٧ ٨ ٩ ٠ ٢ ا ﺎ
    ب ﺑ ﺒ ﺐ ت ﺗ ﺘ ﺖ ث ﺛ
    ﺜ ﺚ ج ﺟ ﺠ ﺞ ح ﺣ ﺤ ﺢ
    خ ﺧ ﺨ ﺦ د ﺪ ذ ﺬ ر ﺮ
    ز ﺰ س ﺳ ﺴ ﺲ ش ﺷ ﺸ ﺶ
    ص ﺻ ﺼ ﺺ ض ﺿ ﻀ ﺾ ط ﻃ
    ﻄ ﻂ ظ ﻇ ﻈ ﻆ ع ﻋ ﻌ ﻊ
    غ ﻏ ﻐ ﻎ ف ﻓ ﻔ ﻒ ق ﻗ
    ﻘ ﻖ ك ﻛ ﻜ ﻚ ل ﻟ ﻠ ﻞ
    م ﻣ ﻤ ﻢ ن ﻧ ﻨ ﻦ ه ﻫ
    ﻬ ﻪ ة ﺔ و ﻮ ي ﻳ ﻴ ﻲ
    ى ﻳ ﻴ ﻰ ء أ ﺄ إ ﺈ ؤ
    ﺆ ئ ﺋ ﺌ ﺊ ﴽ ﴼ آ ﺂ ٱ
    ﭑ ﻻ ﻼ ﻷ ﻸ ﻹ ﻺ ﻻ\u{64b} ﻼ\u{64b} ﻵ
    ﻶ لٱ \u{200d}لٱ ﷲ ـ ـ
",
);

/// Set 14: Arabic letters of other languages, in the same shapes: a joiner stands where Unicode has no code for the
/// shape. Ten to a row.
const ARABIC_MORE: [&str; 220] = words(
    "
    _ _ _ _ _ _ _ _ _ _
    _ _ _ _ _ _ _ _ _ _
    _ _ _ _ _ _ _ _ _ _
    _ _ _ _ _ _ _ \u{64c} \u{64c}\u{651} \u{65a}
    ـ\u{65a} ۴ ۴ ۵ ۶ ۶ ۷ ۸ ٻ ﭔ
    ﭕ ﭓ ڀ ﭜ ﭝ ﭛ پ ﭘ ﭙ ﭗ
    ٹ ﭨ ﭩ ﭧ ټ ټ\u{200d} \u{200d}ټ\u{200d} \u{200d}ټ ٿ ﭤ
    ﭥ ﭣ ٽ ٽ\u{200d} \u{200d}ٽ\u{200d} \u{200d}ٽ ٺ ﭠ ﭡ ﭟ
    ڄ ﭴ ﭵ ﭳ ڃ ﭸ ﭹ ﭷ چ ﭼ
    ﭽ ﭻ ڇ ﮀ ﮁ ﭿ څ څ\u{200d} \u{200d}څ\u{200d} \u{200d}څ
    ځ ځ\u{200d} \u{200d}ځ\u{200d} \u{200d}ځ ڈ ﮉ ډ \u{200d}ډ ڌ ﮅ
    ڏ \u{200d}ڏ ڊ \u{200d}ڊ ڍ ﮃ ړ \u{200d}ړ ڑ ﮍ
    ڙ \u{200d}ڙ ڕ \u{200d}ڕ ڒ \u{200d}ڒ ژ ﮋ ږ \u{200d}ږ
    ږ \u{200d}ږ ښ ښ\u{200d} \u{200d}ښ\u{200d} \u{200d}ښ ڠ ڠ\u{200d} \u{200d}ڠ\u{200d} \u{200d}ڠ
    ڤ ﭬ ﭭ ﭫ ڦ ﭰ ﭱ ﭯ ک ﮐ
    ﮑ ﮏ ک ﮐ ﮑ ﮏ ڪ ڪ\u{200d} \u{200d}ڪ\u{200d} \u{200d}ڪ
    گ ﮔ ﮕ ﮓ گ ﮔ ﮕ ﮓ ݢ ݢ\u{200d}
    \u{200d}ݢ\u{200d} \u{200d}ݢ ڱ ﮜ ﮝ ﮛ ڳ ﮘ ﮙ ﮗ
    ڵ ڵ\u{200d} \u{200d}ڵ\u{200d} \u{200d}ڵ ڵا \u{200d}ڵا ں ں\u{200d} \u{200d}ں\u{200d} ﮟ
    ڼ ڼ\u{200d} \u{200d}ڼ\u{200d} \u{200d}ڼ ڻ ﮢ ﮣ ﮡ ۆ ﯚ
    _ _ ۊ \u{200d}ۊ ہ ﮨ ﮩ ﮧ ێ ێ\u{200d}
    \u{200d}ێ\u{200d} \u{200d}ێ ے ﮯ ڽ ڽ\u{200d} \u{200d}ڽ\u{200d} \u{200d}ڽ ۀ ﮥ
",
);

/// Set 2 of version 5: marks that libraries write foreign names with. Ten to a row.
const PHONETIC_5: [&str; 28] = words(
    "
    \u{a0}\u{323} \u{a0}\u{324} \u{a0}\u{20d8} ˳ \u{a0}\u{315} ꞈ ‗ ˍ ĸ \u{a0}\u{32e}
    ⸯ \u{a0}\u{312} _ _ \u{a0}\u{31c} _ \u{a0}\u{321} \u{a0}\u{322} \u{a0}\u{30d} \u{a0}\u{31b}
    \u{a0}\u{309} _ ʿ ʾ \u{a0}\u{32e} \u{a0}\u{310} ʹ ʺ
",
);

/// Set 5 of version 5. Twenty to a row.
const ICONIC_5: [&str; 35] = words(
    "
    ♥ ♦ ♣ ♠ ♂ ♀ ☼ ☺ ☻ ♪ ♬ ▬ ⌂ ‼ √ ↨ ⌐ ⌙ ◘ ◙
    ↵ ☞ ☜ ✓ ☐ ☒ ☹ ♯ ♭ ♮ ☎ ⌚ ⌛ ℄ ␣
",
);

/// Set 8 of version 5, from 52 on. Ten to a row.
const GREEK_5: [&str; 158] = words(
    "
    ά έ ή ί ϊ ό ύ ϋ ώ ϵ
    ϑ ϰ ϖ ϱ ϒ ϕ ω \u{37e} \u{387} ΄
    ¨ ΅ ῭ \u{1fef} ῀ ᾿ ῾ ͺ ῎ ῞
    ῍ ῝ ῏ ῟ \u{a0}\u{301}\u{345} \u{a0}\u{300}\u{345} \u{a0}\u{342}\u{345} \u{a0}\u{313}\u{345}
        \u{a0}\u{314}\u{345} \u{a0}\u{313}\u{301}\u{345}
    \u{a0}\u{314}\u{301}\u{345} \u{a0}\u{313}\u{300}\u{345} \u{a0}\u{314}\u{300}\u{345}
        \u{a0}\u{313}\u{342}\u{345} \u{a0}\u{314}\u{342}\u{345} ὰ ᾶ ᾳ ᾴ ᾷ
    ἀ ἄ ἂ ἆ ᾀ ᾄ ᾆ ἁ ἅ ἃ
    ἇ ᾁ ᾅ ᾇ ὲ ἐ ἔ ἒ ἑ ἕ
    ἓ ὴ ῆ ῃ ῄ ῂ ῇ ἠ ἤ ἢ
    ἦ ᾐ ᾔ ᾖ ἡ ἥ ἣ ἧ ᾑ ᾕ
    ᾗ ὶ ῖ ΐ ῒ ἰ ἴ ἲ ἶ ἱ
    ἵ ἳ ἷ ὸ ὀ ὄ ὂ ὁ ὅ ὃ
    ὺ ῦ ΰ ῢ ὐ ὔ ὒ ὖ ὑ ὕ
    ὓ ὗ ὼ ῶ ῳ ῴ ῲ ῷ ὠ ὤ
    ὢ ὦ ᾠ ᾤ ᾦ ὡ ὥ ὣ ὧ ᾡ
    ᾥ ᾧ \u{374} ͵ ϛ ϝ ϙ ϡ Ά Έ
    Ή Ί Ό Ύ Ώ Ϊ Ϋ ῥ
",
);

/// Set 9 of version 5, from 25 on. Ten to a row.
const HEBREW_5: [&str; 19] = words(
    "
    \u{fb2a} \u{fb2b} ת \u{fb31} \u{fb3b} \u{fb44} \u{5b4} \u{5b5} \u{5b6} \u{5bb}
    \u{5b8} \u{5b7} \u{5b0} \u{5b2} \u{5b1} \u{5b3} \u{5b9} \u{5bc} ,
",
);

/// Set 10 of version 5, from 66 on. Ten to a row.
const CYRILLIC_5: [&str; 84] = words(
    "
    Ґ ґ Ђ ђ Ѓ ѓ Є є Ѕ ѕ
    І і Ї ї Ј ј Љ љ Њ њ
    Ћ ћ Ќ ќ Ў ў Џ џ Ѣ ѣ
    Ѳ ѳ Ѵ ѵ Ѫ ѫ Ꙁ ꙁ Щ щ
    _ _ Ѧ ѧ А\u{301} а\u{301} Е\u{301} е\u{301} И\u{301} и\u{301}
    О\u{301} о\u{301} У\u{301} у\u{301} Ы\u{301} ы\u{301} Э\u{301} э\u{301} Ю\u{301} ю\u{301}
    Я\u{301} я\u{301} А\u{300} а\u{300} Ѐ ѐ Ё\u{300} ё\u{300} Ѝ ѝ
    О\u{300} о\u{300} У\u{300} у\u{300} Ы\u{300} ы\u{300} Э\u{300} э\u{300} Ю\u{300} ю\u{300}
    Я\u{300} я\u{300} ´ `
",
);

/// Set 11 of version 5: hiragana, brackets and signs, katakana. Twenty to a row.
const KANA_5: [&str; 185] = words(
    "
    ぁ ぃ ぅ ぇ ぉ っ ゃ ゅ ょ ゔ ゕ ゖ あ い う え お か き く
    け こ が ぎ ぐ げ ご さ し す せ そ ざ じ ず ぜ ぞ た ち つ
    て と だ ぢ づ で ど な に ぬ ね の は ひ ふ へ ほ ば び ぶ
    べ ぼ ぱ ぴ ぷ ぺ ぽ ま み む め も や ゆ よ ら り る れ ろ
    わ を ん 〖 〗 【 】 「 」 『 』 ・ 。 、 ゝ ゞ 〃 ー ゛ ゜
    ァ ィ ゥ ェ ォ ッ ャ ュ ョ ヴ ヵ ヶ ア イ ウ エ オ カ キ ク
    ケ コ ガ ギ グ ゲ ゴ サ シ ス セ ソ ザ ジ ズ ゼ ゾ タ チ ツ
    テ ト ダ ヂ ヅ デ ド ナ ニ ヌ ネ ノ ハ ヒ フ ヘ ホ バ ビ ブ
    ベ ボ パ ピ プ ペ ポ マ ミ ム メ モ ヤ ユ ヨ ラ リ ル レ ロ
    ワ ヲ ン ヽ ヾ
",
);

/// The accents that Unicode has loose, without a space that carries them, and their combining marks.
const LOOSE: [(&str, &str); 44] = [
    ("`", "\u{300}"),
    ("¨", "\u{308}"),
    ("¯", "\u{304}"),
    ("´", "\u{301}"),
    ("¸", "\u{327}"),
    ("ˆ", "\u{302}"),
    ("ˇ", "\u{30c}"),
    ("ˉ", "\u{304}"),
    ("ˊ", "\u{301}"),
    ("ˋ", "\u{300}"),
    ("ˍ", "\u{331}"),
    ("ˎ", "\u{316}"),
    ("ˏ", "\u{317}"),
    ("˔", "\u{31d}"),
    ("˕", "\u{31e}"),
    ("˖", "\u{31f}"),
    ("˗", "\u{320}"),
    ("˘", "\u{306}"),
    ("˙", "\u{307}"),
    ("˚", "\u{30a}"),
    ("˛", "\u{328}"),
    ("˜", "\u{303}"),
    ("˝", "\u{30b}"),
    ("ˬ", "\u{32c}"),
    ("˳", "\u{325}"),
    ("ͺ", "\u{345}"),
    ("΄", "\u{301}"),
    ("΅", "\u{308}\u{301}"),
    ("᾿", "\u{313}"),
    ("῀", "\u{342}"),
    ("῍", "\u{313}\u{300}"),
    ("῎", "\u{313}\u{301}"),
    ("῏", "\u{313}\u{342}"),
    ("῝", "\u{314}\u{300}"),
    ("῞", "\u{314}\u{301}"),
    ("῟", "\u{314}\u{342}"),
    ("῭", "\u{308}\u{300}"),
    ("\u{1fef}", "\u{300}"),
    ("῾", "\u{314}"),
    ("‗", "\u{333}"),
    ("‾", "\u{305}"),
    ("⌒", "\u{311}"),
    ("ⸯ", "\u{33e}"),
    ("ꞈ", "\u{32d}"),
];

/// Letters with a mark behind them, and the same as one code: mark, letters, codes.
const MARKED: &[(char, &str, &str)] = &[
    ('\u{300}', "AEIOUaeiouЕИеиYyἀἁἐἑἠἡἰἱὀὁὐὑὠὡαεηιου", "ÀÈÌÒÙàèìòùЀЍѐѝỲỳἂἃἒἓἢἣἲἳὂὃὒὓὢὣὰὲὴὶὸὺ"),
    ('\u{300}', "ω᾿ϊ῾ϋ¨", "ὼ῍ῒ῝ῢ῭"),
    ('\u{301}', "AEIOUYaeiouyCcLlNnRrSsZzGg¨ΑΕΗΙΟΥΩϊα", "ÁÉÍÓÚÝáéíóúýĆćĹĺŃńŔŕŚśŹźǴǵ΅ΆΈΉΊΌΎΏΐά"),
    ('\u{301}', "εηιϋουωГКгкἀἁἐἑἠἡἰἱὀὁὐὑὠὡ᾿῾", "έήίΰόύώЃЌѓќἄἅἔἕἤἥἴἵὄὅὔὕὤὥ῎῞"),
    ('\u{302}', "AEIOUaeiouCcGgHhJjSsWwYy", "ÂÊÎÔÛâêîôûĈĉĜĝĤĥĴĵŜŝŴŵŶŷ"),
    ('\u{303}', "ANOanoIiUu", "ÃÑÕãñõĨĩŨũ"),
    ('\u{304}', "AaEeIiOoUuИиУу", "ĀāĒēĪīŌōŪūӢӣӮӯ"),
    ('\u{306}', "AaEeGgIiOoUuУИиу", "ĂăĔĕĞğĬĭŎŏŬŭЎЙйў"),
    ('\u{307}', "CcEeGgIZz", "ĊċĖėĠġİŻż"),
    ('\u{308}', "AEIOUaeiouyYΙΥιυЕІеі", "ÄËÏÖÜäëïöüÿŸΪΫϊϋЁЇёї"),
    ('\u{30a}', "AaUu", "ÅåŮů"),
    ('\u{30b}', "OoUu", "ŐőŰű"),
    ('\u{30c}', "CcDdEeLlNnRrSsTtZzGg", "ČčĎďĚěĽľŇňŘřŠšŤťŽžǦǧ"),
    ('\u{313}', "αεηιουωρ", "ἀἐἠἰὀὐὠῤ"),
    ('\u{314}', "αεηιουωρ", "ἁἑἡἱὁὑὡῥ"),
    ('\u{31b}', "OoUu", "ƠơƯư"),
    ('\u{327}', "CcGgKkLlNnRrSsTt", "ÇçĢģĶķĻļŅņŖŗŞşŢţ"),
    ('\u{328}', "AaEeIiUu", "ĄąĘęĮįŲų"),
    ('\u{338}', "∃∈∣∥∼≃≅≈=≡≍<>≤≥≺≻⊂⊃⊆⊇≼≽⊑⊒", "∄∉∤∦≁≄≇≉≠≢≭≮≯≰≱⊀⊁⊄⊅⊈⊉⋠⋡⋢⋣"),
    ('\u{342}', "ἀἁἠἡἰἱὐὑὠὡαη᾿ι῾υω", "ἆἇἦἧἶἷὖὗὦὧᾶῆ῏ῖ῟ῦῶ"),
    ('\u{345}', "ἀἁἂἃἄἅἆἇἠἡἢἣἤἥἦἧὠὡὢὣὤὥὦὧὰαάᾶὴηήῆὼωώῶ", "ᾀᾁᾂᾃᾄᾅᾆᾇᾐᾑᾒᾓᾔᾕᾖᾗᾠᾡᾢᾣᾤᾥᾦᾧᾲᾳᾴᾷῂῃῄῇῲῳῴῷ"),
    ('\u{5b4}', "י", "\u{fb1d}"),
    ('\u{5b7}', "ײ", "\u{fb1f}"),
    ('\u{5b9}', "ו", "\u{fb4b}"),
    (
        '\u{5bc}',
        "אבגדהוזטיךכל",
        "\u{fb30}\u{fb31}\u{fb32}\u{fb33}\u{fb34}\u{fb35}\u{fb36}\u{fb38}\u{fb39}\u{fb3a}\u{fb3b}\u{fb3c}",
    ),
    ('\u{5bc}', "מנספצקשת", "\u{fb3e}\u{fb40}\u{fb41}\u{fb44}\u{fb46}\u{fb47}\u{fb49}\u{fb4a}"),
    ('\u{5bf}', "בפ", "\u{fb4c}\u{fb4e}"),
    ('\u{5c1}', "ש\u{fb49}", "\u{fb2a}\u{fb2c}"),
    ('\u{5c2}', "ש\u{fb49}", "\u{fb2b}\u{fb2d}"),
    ('\u{653}', "ا", "آ"),
    ('\u{654}', "اويە", "أؤئۀ"),
    ('\u{655}', "ا", "إ"),
    ('\u{3099}', "かきくけこさしすせそたち", "がぎぐげござじずぜぞだぢ"),
    ('\u{3099}', "つてとはひふへほうゝカキ", "づでどばびぶべぼゔゞガギ"),
    ('\u{3099}', "クケコサシスセソタチツテ", "グゲゴザジズゼゾダヂヅデ"),
    ('\u{3099}', "トハヒフヘホウヽ", "ドバビブベボヴヾ"),
    ('\u{309a}', "はひふへほハヒフヘホ", "ぱぴぷぺぽパピプペポ"),
];

/// Codes that Unicode has twice, and the one that is used.
const SAME: [(char, char); 21] = [
    ('\u{1f71}', 'ά'),
    ('\u{1f73}', 'έ'),
    ('\u{1f75}', 'ή'),
    ('\u{1f77}', 'ί'),
    ('\u{1f79}', 'ό'),
    ('\u{1f7b}', 'ύ'),
    ('\u{1f7d}', 'ώ'),
    ('\u{1fbb}', 'Ά'),
    ('\u{1fbe}', 'ι'),
    ('\u{1fc9}', 'Έ'),
    ('\u{1fcb}', 'Ή'),
    ('\u{1fd3}', 'ΐ'),
    ('\u{1fdb}', 'Ί'),
    ('\u{1fe3}', 'ΰ'),
    ('\u{1feb}', 'Ύ'),
    ('\u{1fee}', '΅'),
    ('\u{1ff9}', 'Ό'),
    ('\u{1ffb}', 'Ώ'),
    ('\u{1ffd}', '´'),
    ('\u{2126}', 'Ω'),
    ('\u{212a}', 'K'),
];

#[cfg(test)]
mod tests {
    use super::*;

    const VERSIONS: [Version; 3] = [Version::Five0, Version::Five1, Version::Six];

    /// The characters that a version has and that Unicode has too, with their text.
    fn all(version: Version) -> impl Iterator<Item = (u8, u8, &'static str)> {
        (0..15)
            .flat_map(|set| (0..=255).map(move |number| (set, number)))
            .filter(move |&(set, number)| Known { text: "", set, number }.is_in(version))
            .filter_map(move |(set, number)| Some((set, number, text_of(set, number, version)?)))
    }

    /// A text with each mark behind its letter.
    fn apart(text: &str) -> String {
        let mut all: Vec<char> = text.chars().collect();
        let mut at = 0;
        while at < all.len() {
            let pair = MARKED.iter().find_map(|(mark, letters, whole)| {
                letters
                    .chars()
                    .zip(whole.chars())
                    .find(|(_, one)| *one == all[at])
                    .map(|(letter, _)| [letter, *mark])
            });
            match pair {
                Some(pair) => drop(all.splice(at..=at, pair)),
                None => at += 1,
            }
        }
        all.into_iter().collect()
    }

    #[test]
    fn every_character_comes_back() {
        for version in VERSIONS {
            let mut others = Vec::new();
            for (set, number, text) in all(version) {
                let (to_set, to_number, length) = first(text, version).unwrap();
                assert_eq!(length, text.len(), "{set},{number}");
                assert_eq!(text_of(to_set, to_number, version), Some(text), "{set},{number}");
                assert_eq!(
                    first(&format!("{text}x"), version),
                    Some((to_set, to_number, length)),
                    "{set},{number}"
                );
                let apart = apart(text);
                assert_eq!(first(&apart, version), Some((to_set, to_number, apart.len())), "{set},{number}");
                // In set 7 most have the text of a sign in another set or of another size.
                if (to_set, to_number) != (set, number) && set != 7 {
                    others.push((set, number));
                }
            }
            let expected = if version == Version::Six { DOUBLE_6 } else { DOUBLE_5 };
            let mut expected: Vec<(u8, u8)> = expected
                .iter()
                .flat_map(|(set, numbers)| numbers.iter().map(|number| (*set, *number)))
                .collect();
            if version == Version::Five0 {
                // The plain script P came with 5.1.
                expected
                    .retain(|&(set, number)| (set, number) != (6, 108) && number < IN_5_0[usize::from(set)]);
            }
            assert_eq!(others, expected, "{version:?}");
        }
    }

    /// What comes back as another character with the same text in version 5.1, but for set 7.
    const DOUBLE_5: &[(u8, &[u8])] = &[
        (1, &[0, 13, 131, 228, 229]),
        (2, &[4, 24]),
        (4, &[57, 77]),
        (6, &[5, 32, 34, 93, 94, 108, 109, 143, 221, 226, 227, 228, 230, 231, 232]),
        (8, &[4, 38, 68, 72]),
        (9, &[43]),
        (10, &[104, 105, 148, 149]),
    ];

    /// The same for version 6.
    const DOUBLE_6: &[(u8, &[u8])] = &[
        (1, &[0, 11, 13, 131, 228, 229, 238]),
        (2, &[12, 23, 24, 25, 27, 31, 44, 46, 49, 50, 121, 127]),
        (4, &[57, 77]),
        (5, &[30, 72, 108, 110, 115, 116, 135, 136, 144, 160, 213, 214, 215]),
        (6, &[5, 32, 34, 93, 94, 108, 109, 143, 221, 226, 227, 228, 230, 231, 232]),
        (8, &[4, 38, 78, 84]),
        (9, &[42, 47, 83]),
        (10, &[76, 77, 140, 141, 200, 201, 202, 203, 205, 206, 207, 208, 209]),
        (13, &[18, 32, 39, 43, 44, 45, 46, 57, 161, 162, 195]),
        (14, &[37, 38, 42, 45, 130, 131, 152, 153, 154, 155, 164, 165, 166, 167]),
    ];

    #[test]
    fn ascii_is_set_0() {
        for version in VERSIONS {
            for number in 0..=255 {
                let text = char::from(number).to_string();
                let is_printed = (32..127).contains(&number);
                assert_eq!(text_of(0, number, version), is_printed.then_some(text.as_str()));
                if number < 128 {
                    assert_eq!(first(&text, version), is_printed.then_some((0, number, 1)));
                }
            }
        }
    }

    #[test]
    fn ends_of_the_sets() {
        let ends = |version| {
            let end = |set| (0..=255).rev().find(|&number| text_of(set, number, version).is_some());
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 255].map(|set| end(set).unwrap_or(0))
        };
        assert_eq!(ends(Version::Five1), [233, 27, 51, 84, 34, 234, 224, 209, 43, 149, 184, 0, 0, 0, 0, 0]);
        assert_eq!(
            ends(Version::Six),
            [241, 144, 51, 101, 254, 237, 224, 218, 118, 249, 62, 0, 195, 219, 0, 0]
        );
    }

    #[test]
    fn some_of_each_set() {
        let five = |set, number| text_of(set, number, Version::Five1).unwrap();
        let six = |set, number| text_of(set, number, Version::Six).unwrap();
        for text_of in [five, six] {
            assert_eq!(
                [23, 41, 71, 95, 150, 184].map(|number| text_of(1, number)),
                ["ß", "é", "ü", "ą", "Ŀ", "Ţ"]
            );
            assert_eq!(
                [0, 7, 8, 18, 19, 51].map(|number| text_of(3, number)),
                ["░", "▄", "─", "┼", "═", "╷"]
            );
            assert_eq!(
                [0, 5, 6, 29, 32, 33, 34].map(|number| text_of(4, number)),
                ["•", "¶", "§", "‘", "“", "–", "—"]
            );
            assert_eq!(
                [0, 2, 21, 40, 73, 122].map(|number| text_of(6, number)),
                ["−", "≤", "→", "∫", "⌈", "∀"]
            );
            assert_eq!([0, 6, 21, 104].map(|number| text_of(7, number)), ["⌠", "∑", "{", "⎛"]);
            assert_eq!([0, 1, 39, 51].map(|number| text_of(8, number)), ["Α", "α", "ς", "ω"]);
            assert_eq!([0, 24].map(|number| text_of(9, number)), ["א", "ר"]);
            assert_eq!([0, 13, 65].map(|number| text_of(10, number)), ["А", "ё", "я"]);
        }
        assert_eq!(
            [(1, 24), (4, 72), (5, 0), (8, 52), (9, 27)].map(|(set, number)| five(set, number)),
            ["ı", "Ⓤ", "♥", "ά", "ת"]
        );
        assert_eq!(
            [(1, 24), (4, 72), (5, 0), (8, 52), (9, 27)].map(|(set, number)| six(set, number)),
            ["ĸ", "€", "♡", "Ά", "־"]
        );
        assert_eq!(
            [(2, 22), (10, 70), (11, 12), (11, 184)].map(|(set, number)| five(set, number)),
            ["ʿ", "Ѓ", "あ", "ヾ"]
        );
        assert_eq!(
            [(2, 66), (10, 210), (11, 16), (13, 61)].map(|(set, number)| six(set, number)),
            ["ə", "ა", "ｱ", "ﺑ"]
        );
        assert_eq!([six(14, 56), six(14, 65), six(10, 207)], ["پ", "ټ\u{200d}", " "]);
    }

    #[test]
    fn first_takes_the_longest() {
        for version in VERSIONS {
            for text in ["é", "e\u{301}"] {
                assert_eq!(first(&format!("{text}t"), version), Some((1, 41, text.len())));
            }
            // A letter that needs its mark, one that has only the first of two, and a mark that no letter takes.
            assert_eq!(first("n\u{304}", version), Some((1, 217, 3)));
            assert_eq!(first("e\u{302}\u{301}", version), Some((1, 43, 3)));
            assert_eq!(first("q\u{303}", version), Some((0, b'q', 1)));
            assert_eq!(first("\u{303}", version), Some((1, 2, 2)));
            assert_eq!(first("“a”", version), Some((4, 32, 3)));
            assert_eq!(
                first("Ω", version),
                first("\u{2126}", version).map(|(set, number, _)| (set, number, 2))
            );
            for text in ["", "\t", "\n", "\u{7f}", "\u{85}", "漢", "ế", "\u{e000}"] {
                assert_eq!(first(text, version), None, "{text:?}");
            }
        }
        // Three marks on a letter of Greek.
        assert_eq!(first("α\u{313}\u{301}\u{345}", Version::Six).map(|found| found.2), Some(8));
        assert_eq!(first("\u{1f71}", Version::Five0), Some((8, 52, 3)));
        for version in [Version::Five0, Version::Five1] {
            let found =
                ["ש", "ש\u{5c1}", "\u{fb2a}", "ש\u{5c2}", "ש\u{5bc}"].map(|text| first(text, version));
            assert_eq!(
                found,
                [(25, 2), (25, 4), (25, 3), (26, 4), (25, 2)]
                    .map(|(number, length)| Some((9, number, length)))
            );
        }
        assert_eq!(
            ["ש", "ש\u{5bc}\u{5c1}"].map(|text| first(text, Version::Six)),
            [Some((9, 25, 2)), Some((9, 117, 6))]
        );
        // Characters that came with 5.1 and with 6.
        assert_eq!(VERSIONS.map(|version| first("␉", version)), [None, Some((4, 79, 3)), Some((4, 79, 3))]);
        assert_eq!(VERSIONS.map(|version| first("€", version)), [None, None, Some((4, 72, 3))]);
        assert_eq!(VERSIONS.map(|version| first("ℋ", version)), [None, Some((6, 233, 3)), Some((6, 233, 3))]);
    }

    #[test]
    fn marks_of_loose_accents() {
        for version in VERSIONS {
            let of_set_1 = [0, 2, 3, 6, 7, 17, 19].map(|number| combining(1, number, version).unwrap());
            assert_eq!(
                of_set_1,
                ["\u{300}", "\u{303}", "\u{302}", "\u{301}", "\u{308}", "\u{327}", "\u{30c}"]
            );
            assert_eq!(
                [(0, b'`'), (0, b'^'), (1, 1), (1, 23), (12, 0)]
                    .map(|(set, number)| combining(set, number, version)),
                [None; 5]
            );
        }
        assert_eq!(text_of(8, 80, Version::Five1), Some("῎"));
        assert_eq!(combining(8, 80, Version::Five1), Some("\u{313}\u{301}"));
        assert_eq!(combining(8, 98, Version::Six), Some("\u{301}\u{345}"));
        assert_eq!(
            [combining(9, 36, Version::Five0), combining(9, 36, Version::Six)],
            [Some("\u{5b7}"), Some("\u{5b4}")]
        );
        assert_eq!(
            [(10, 148), (10, 149)].map(|(set, number)| combining(set, number, Version::Five1)),
            [Some("\u{301}"), Some("\u{300}")]
        );
        assert_eq!(
            [combining(13, 10, Version::Six), combining(13, 11, Version::Six)],
            [Some("\u{64e}"), None]
        );
        for version in VERSIONS {
            for (set, number, _) in all(version) {
                if let Some(marks) = combining(set, number, version) {
                    let (to_set, to_number, length) = first(marks, version).unwrap();
                    assert_eq!(length, marks.len(), "{set},{number}");
                    assert_eq!(combining(to_set, to_number, version), Some(marks), "{set},{number}");
                }
            }
        }
    }

    #[test]
    fn texts_are_printed_characters() {
        for version in VERSIONS {
            for (set, number, text) in all(version) {
                assert!(!text.is_empty() && text.chars().count() <= LONGEST);
                for c in text.chars() {
                    let is_mark = is_point(c)
                        || matches!(c, '\u{300}'..='\u{36f}' | '\u{670}' | '\u{20d0}'..='\u{20e1}');
                    // Rust writes a code as a number when it is not assigned, for private use or not printed.
                    let is_printed = c.is_ascii_graphic() || c.escape_debug().count() == 1;
                    let is_joint = matches!(c, '\u{a0}' | '\u{200d}');
                    assert!(is_mark || is_printed || is_joint, "{set},{number}: {c:?}");
                }
            }
        }
    }
}
