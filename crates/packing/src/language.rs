//! The numbers that Microsoft's formats have for languages, and the names of today (BCP 47).

/// Sorted by number.
const LANGUAGES: &[(u16, &str)] = &[
    (0x0401, "ar-SA"),
    (0x0402, "bg-BG"),
    (0x0403, "ca-ES"),
    (0x0404, "zh-TW"),
    (0x0405, "cs-CZ"),
    (0x0406, "da-DK"),
    (0x0407, "de-DE"),
    (0x0408, "el-GR"),
    (0x0409, "en-US"),
    (0x040b, "fi-FI"),
    (0x040c, "fr-FR"),
    (0x040d, "he-IL"),
    (0x040e, "hu-HU"),
    (0x040f, "is-IS"),
    (0x0410, "it-IT"),
    (0x0411, "ja-JP"),
    (0x0412, "ko-KR"),
    (0x0413, "nl-NL"),
    (0x0414, "nb-NO"),
    (0x0415, "pl-PL"),
    (0x0416, "pt-BR"),
    (0x0418, "ro-RO"),
    (0x0419, "ru-RU"),
    (0x041a, "hr-HR"),
    (0x041b, "sk-SK"),
    (0x041c, "sq-AL"),
    (0x041d, "sv-SE"),
    (0x041e, "th-TH"),
    (0x041f, "tr-TR"),
    (0x0420, "ur-PK"),
    (0x0421, "id-ID"),
    (0x0422, "uk-UA"),
    (0x0423, "be-BY"),
    (0x0424, "sl-SI"),
    (0x0425, "et-EE"),
    (0x0426, "lv-LV"),
    (0x0427, "lt-LT"),
    (0x0429, "fa-IR"),
    (0x042a, "vi-VN"),
    (0x042d, "eu-ES"),
    (0x0436, "af-ZA"),
    (0x0438, "fo-FO"),
    (0x0439, "hi-IN"),
    (0x043e, "ms-MY"),
    (0x0456, "gl-ES"),
    (0x0462, "fy-NL"),
    (0x0804, "zh-CN"),
    (0x0807, "de-CH"),
    (0x0809, "en-GB"),
    (0x080a, "es-MX"),
    (0x080c, "fr-BE"),
    (0x0810, "it-CH"),
    (0x0813, "nl-BE"),
    (0x0814, "nn-NO"),
    (0x0816, "pt-PT"),
    (0x0c07, "de-AT"),
    (0x0c09, "en-AU"),
    (0x0c0a, "es-ES"),
    (0x0c0c, "fr-CA"),
    (0x1009, "en-CA"),
    (0x100c, "fr-CH"),
    (0x1409, "en-NZ"),
    (0x1809, "en-IE"),
    (0x1c09, "en-ZA"),
];

/// The name of the language with this number, if it is one of those known here.
pub fn name(number: u16) -> Option<&'static str> {
    // Spanish has two numbers for its two ways of sorting.
    let number = if number == 0x040a { 0x0c0a } else { number };
    LANGUAGES.binary_search_by_key(&number, |&(n, _)| n).ok().map(|at| LANGUAGES[at].1)
}

/// The number of the language with this name.
pub fn number(name: &str) -> Option<u16> {
    LANGUAGES.iter().find(|(_, own)| own.eq_ignore_ascii_case(name)).map(|&(n, _)| n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_names() {
        assert!(LANGUAGES.is_sorted_by(|a, b| a.0 < b.0));
        assert!(LANGUAGES.iter().all(|&(n, own)| name(n) == Some(own) && number(own) == Some(n)));
        assert_eq!((name(1043), name(0x40a), name(1024)), (Some("nl-NL"), Some("es-ES"), None));
    }
}
