//! An RTF file as it is: groups, control words, symbols and text, each with its own bytes.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};

/// An RTF file, taken apart. Together its tokens have every byte of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    /// Its tokens, in order.
    pub tokens: Vec<Token<'a>>,
}

/// A part of an RTF file, by the bytes it is written with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token<'a>(Cow<'a, [u8]>);

/// What a [`Token`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind<'t> {
    /// A group begins.
    Open,
    /// A group ends.
    Close,
    /// A control word and its number.
    Word(&'t str, Option<i32>),
    /// A backslash and a character that is no letter; also a last backslash with nothing after it, as `\`.
    Symbol(u8),
    /// A byte of text, written as `\'` and two digits.
    Hex(u8),
    /// Bytes of text.
    Text(&'t [u8]),
    /// Line ends and zeros, which mean nothing.
    Nothing,
    /// The bytes that `\bin` announces.
    Binary(&'t [u8]),
}

/// Whether a file is RTF, by how it begins. That of Pocket Word has a name of its own.
pub fn is_rtf(data: &[u8]) -> bool {
    let start = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data).trim_ascii_start();
    [&b"{\\rtf"[..], b"{\\pwd"].iter().any(|name| start.starts_with(name))
}

impl<'a> File<'a> {
    /// Takes a file apart.
    pub fn parse(data: &'a [u8], limits: &Limits) -> Result<File<'a>, Error> {
        if !is_rtf(data) {
            return Err(Error::NotThisFormat);
        }
        let mut budget = Budget::new(limits);
        budget.work(data.len())?;
        let mut tokens = Vec::new();
        let mut rest = data;
        while !rest.is_empty() {
            let (token, after) = rest.split_at(length(rest));
            if tokens.len() == tokens.capacity() {
                budget.memory(tokens.len().max(64) * size_of::<Token<'_>>())?;
            }
            tokens.push(Token(Cow::Borrowed(token)));
            rest = after;
        }
        Ok(File { tokens })
    }

    /// Puts it together again.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.tokens.iter().map(|token| token.0.len()).sum());
        self.tokens.iter().for_each(|token| bytes.extend_from_slice(&token.0));
        bytes
    }
}

/// How many bytes the first token takes.
fn length(data: &[u8]) -> usize {
    let means_nothing = |b: &u8| matches!(b, b'\r' | b'\n' | 0);
    let run = |stops: &dyn Fn(&u8) -> bool| data.iter().position(stops).unwrap_or(data.len());
    match data[0] {
        b'{' | b'}' => 1,
        b'\\' => match data.get(1) {
            None => 1,
            Some(b'\'') if data.get(2..4).is_some_and(|d| d.iter().all(u8::is_ascii_hexdigit)) => 4,
            Some(b) if b.is_ascii_alphabetic() => {
                let word = Word::of(data);
                word.length + word.announced().min(data.len() - word.length)
            }
            Some(_) => 2,
        },
        b if means_nothing(&b) => run(&|b| !means_nothing(b)),
        _ => run(&|b| matches!(b, b'{' | b'}' | b'\\') || means_nothing(b)),
    }
}

/// A control word at the start of some bytes.
struct Word<'t> {
    name: &'t str,
    number: Option<i32>,
    /// How many bytes it takes with the space that may end it.
    length: usize,
}

impl Word<'_> {
    fn of(data: &[u8]) -> Word<'_> {
        let digits_from = |at: usize| data[at..].iter().take_while(|b| b.is_ascii_digit()).count();
        let name = &data[1..];
        let name = &name[..name.iter().take_while(|b| b.is_ascii_alphabetic()).count()];
        let mut at = 1 + name.len();
        let is_negative = data.get(at) == Some(&b'-') && digits_from(at + 1) > 0;
        at += usize::from(is_negative);
        let digits = &data[at..at + digits_from(at)];
        at += digits.len();
        let size = digits.iter().fold(0u64, |n, d| n.saturating_mul(10).saturating_add(u64::from(d - b'0')));
        let number = match (i32::try_from(size), u32::try_from(size)) {
            (Ok(size), _) if is_negative => -size,
            (Ok(size), _) => size,
            // Some programs write a negative number without its sign, as in the number of a list.
            (_, Ok(size)) if !is_negative => size.cast_signed(),
            // Larger numbers are as large as can be.
            _ if is_negative => -i32::MAX,
            _ => i32::MAX,
        };
        Word {
            name: str::from_utf8(name).unwrap_or(""),
            number: (!digits.is_empty()).then_some(number),
            length: at + usize::from(data.get(at) == Some(&b' ')),
        }
    }

    /// How many bytes that are no RTF it says will follow.
    fn announced(&self) -> usize {
        if self.name == "bin" { usize::try_from(self.number.unwrap_or(0)).unwrap_or(0) } else { 0 }
    }
}

impl Token<'_> {
    /// The bytes it is written with.
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// What it is.
    pub fn kind(&self) -> Kind<'_> {
        let data = &*self.0;
        match data {
            [] | [b'\r' | b'\n' | 0, ..] => Kind::Nothing,
            [b'{', ..] => Kind::Open,
            [b'}', ..] => Kind::Close,
            [b'\\'] => Kind::Symbol(b'\\'),
            [b'\\', b'\'', high, low] => {
                let digit = |b: u8| char::from(b).to_digit(16).unwrap_or(0) as u8;
                Kind::Hex(digit(*high) << 4 | digit(*low))
            }
            [b'\\', b, ..] if b.is_ascii_alphabetic() => {
                let word = Word::of(data);
                if word.name == "bin" {
                    Kind::Binary(&data[word.length..])
                } else {
                    Kind::Word(word.name, word.number)
                }
            }
            [b'\\', b, ..] => Kind::Symbol(*b),
            text => Kind::Text(text),
        }
    }
}

/// Writes tokens, so that reading their bytes gives the same tokens again.
#[derive(Default)]
pub(crate) struct Tokens(Vec<Token<'static>>);

impl Tokens {
    pub(crate) fn file(self) -> File<'static> {
        File { tokens: self.0 }
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    fn push(&mut self, bytes: Vec<u8>) {
        self.0.push(Token(Cow::Owned(bytes)));
    }

    pub(crate) fn open(&mut self) {
        self.0.push(Token(Cow::Borrowed(b"{")));
    }

    pub(crate) fn close(&mut self) {
        self.0.push(Token(Cow::Borrowed(b"}")));
    }

    /// A control word without a number. `name` has letters only.
    pub(crate) fn word(&mut self, name: &str) {
        self.push([b"\\", name.as_bytes()].concat());
    }

    /// A control word with a number.
    pub(crate) fn number(&mut self, name: &str, n: i32) {
        self.push(format!("\\{name}{n}").into_bytes());
    }

    /// `\*`: a reader that does not know the next word leaves the group out.
    pub(crate) fn star(&mut self) {
        self.symbol(b'*');
    }

    pub(crate) fn symbol(&mut self, symbol: u8) {
        self.push(vec![b'\\', symbol]);
    }

    pub(crate) fn hex(&mut self, b: u8) {
        self.push(format!("\\'{b:02x}").into_bytes());
    }

    /// Text of printable ASCII without `\`, `{` and `}`.
    pub(crate) fn text(&mut self, text: &[u8]) {
        let Some(first) = text.first() else { return };
        if let Some(last) = self.0.last_mut() {
            match last.kind() {
                Kind::Text(_) => return last.0.to_mut().extend_from_slice(text),
                // What would be taken for a part of the word needs a space before it.
                Kind::Word(..) if first.is_ascii_alphanumeric() || matches!(first, b' ' | b'-') => {
                    last.0.to_mut().push(b' ');
                }
                _ => {}
            }
        }
        self.push(text.to_vec());
    }

    /// The end of a line of the file, which means nothing in it.
    pub(crate) fn line(&mut self) {
        if !matches!(self.0.last().map(Token::kind), Some(Kind::Nothing)) {
            self.0.push(Token(Cow::Borrowed(b"\n")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(data: &[u8]) -> File<'_> {
        File::parse(data, &Limits::default()).unwrap()
    }

    #[test]
    fn large_numbers() {
        let number = |text: &str| Word::of(text.as_bytes()).number.unwrap();
        assert_eq!(number(r"\listid2505818058"), 2_505_818_058_u32.cast_signed());
        assert_eq!([number(r"\li4294967295"), number(r"\li-2147483648")], [-1, -i32::MAX]);
        assert_eq!([number(r"\li4294967296"), number(r"\li-4294967295")], [i32::MAX, -i32::MAX]);
    }

    #[test]
    fn tokens() {
        use Kind::*;
        let data = b"{\\rtf1\\b0 a b\\par\r\n c\\'e9\\'g\\~\\li-20\\tx- \\bin3 }}}{\\fs99999999999\\u-99999999999\0}\\";
        let file = parse(data);
        let kinds: Vec<_> = file.tokens.iter().map(Token::kind).collect();
        assert_eq!(
            kinds,
            [
                Open,
                Word("rtf", Some(1)),
                Word("b", Some(0)),
                Text(b"a b"),
                Word("par", None),
                Nothing,
                Text(b" c"),
                Hex(0xe9),
                Symbol(b'\''),
                Text(b"g"),
                Symbol(b'~'),
                Word("li", Some(-20)),
                Word("tx", None),
                Text(b"- "),
                Binary(b"}}}"),
                Open,
                Word("fs", Some(i32::MAX)),
                Word("u", Some(-i32::MAX)),
                Nothing,
                Close,
                Symbol(b'\\'),
            ]
        );
        assert_eq!(file.to_bytes(), data);
    }

    #[test]
    fn what_is_cut_off() {
        for data in [
            &b"{\\rtf\\bin99 ab"[..],
            b"{\\rtf\\bin5",
            b"{\\rtf\\'",
            b"{\\rtf\\'e",
            b"{\\rtf-",
            b"{\\rtf\\bin-3 a",
        ] {
            assert_eq!(parse(data).to_bytes(), data);
        }
        assert_eq!(parse(b"{\\rtf\\bin99 ab").tokens[2].kind(), Kind::Binary(b"ab"));
    }

    #[test]
    fn what_is_rtf() {
        assert!(is_rtf(b"{\\rtf1 a}") && is_rtf(b"\xef\xbb\xbf\r\n {\\rtf"));
        assert!(is_rtf(b"{\\pwd2 a}") && !is_rtf(b"{\\pwi\x15"));
        assert!(!is_rtf(b"") && !is_rtf(b"{\\rt") && !is_rtf(b"a{\\rtf1"));
        assert_eq!(File::parse(b"no", &Limits::default()), Err(Error::NotThisFormat));
    }

    #[test]
    fn limits_hold() {
        let data = [b"{\\rtf1", &b"{}".repeat(100_000)[..]].concat();
        let limits = Limits { memory: 1 << 20, ..Limits::default() };
        assert_eq!(File::parse(&data, &limits), Err(Error::Limit(docmeleon_core::Limit::Memory)));
        let limits = Limits { work: 1000, ..Limits::default() };
        assert_eq!(File::parse(&data, &limits), Err(Error::Limit(docmeleon_core::Limit::Work)));
    }

    #[test]
    fn written_tokens_are_read_as_the_same() {
        let mut out = Tokens::default();
        out.open();
        out.number("rtf", 1);
        out.word("b");
        out.text(b"5 a");
        out.text(b"-");
        out.word("i");
        out.text(b"(");
        out.number("li", -3);
        out.text(b" x");
        out.line();
        out.line();
        out.text(b"y");
        out.hex(0xe9);
        out.symbol(b'{');
        out.word("tab");
        out.line();
        out.text(b"z");
        out.close();
        let file = out.file();
        let bytes = file.to_bytes();
        assert_eq!(String::from_utf8_lossy(&bytes), "{\\rtf1\\b 5 a-\\i(\\li-3  x\ny\\'e9\\{\\tab\nz}");
        assert_eq!(parse(&bytes), file);
    }
}
