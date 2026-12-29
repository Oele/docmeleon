//! Numbers and signs before paragraphs.

use docmeleon_core::Length;
use docmeleon_text::{CharProps, LabelEnd, LabelPart, Level, List, NumberKind, ParaProps};

use crate::bytes::{Bytes, Record, Records};
use crate::letters::{self, Names};

/// A numbering of the file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Numbering {
    pub(crate) name: Option<String>,
    /// By their number from 0; those that the file does not have are none.
    pub(crate) levels: Vec<Option<Stage>>,
}

/// A level of one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Stage {
    before: String,
    behind: String,
    kind: u8,
    sign: String,
    /// How many levels its number shows.
    shown: u8,
    start: u16,
    /// How far its paragraphs are further in, and how much further their first line.
    pub(crate) left: Length,
    pub(crate) first: Length,
    font: Option<String>,
}

/// Kinds of numbers.
const NOTHING: u8 = 5;
const SIGN: u8 = 6;
/// A picture is the sign.
const PICTURE: u8 = 8;
/// The sign that a level has before somebody chooses another.
const BULLET: u8 = 0x95;

/// What numbers of a kind look like; none if they are none.
pub(crate) fn kind(number: u8) -> Option<NumberKind> {
    Some(match number {
        0 | 9 => NumberKind::UpperLetter,
        1 | 10 => NumberKind::LowerLetter,
        2 => NumberKind::UpperRoman,
        3 => NumberKind::LowerRoman,
        4 => NumberKind::Decimal,
        _ => return None,
    })
}

impl Stage {
    /// What a level is that the file does not have, because nobody changed it. Signs have the full stop behind them that belongs to
    /// this one.
    fn usual(at: usize) -> Stage {
        const STEP: i64 = 283;
        Stage {
            before: String::new(),
            behind: ".".to_owned(),
            kind: 4,
            sign: letters::text(1, &[BULLET]),
            shown: 1,
            start: 1,
            left: Length::twips(STEP * (at as i64 + 1)),
            first: Length::twips(-STEP),
            font: None,
        }
    }

    fn of(record: &Record<'_>, set: u8) -> Option<Stage> {
        let mut bytes = Bytes(record.body);
        let words = [bytes.words()?, bytes.words()?, bytes.words()?, bytes.words()?];
        let [before, behind, font, _] = words.map(|words| letters::text(set, words));
        bytes.word()?;
        let (kind, sign, shown) = (bytes.byte()?, bytes.byte()?, bytes.byte()?);
        let start = bytes.word()?;
        bytes.byte()?;
        let (left, first) = (bytes.int()?, bytes.int()?);
        let font = font.split(';').next().map(str::trim).unwrap_or_default();
        let set = bytes.take(2).and_then(|_| bytes.byte()).unwrap_or(0);
        let has_signs = letters::has_signs(font, set);
        let sign = match kind {
            // The bullet that was there before the picture.
            PICTURE => letters::text(1, &[BULLET]),
            _ if has_signs => letters::signs(&[sign]),
            _ => letters::text(1, &[sign]),
        };
        Some(Stage {
            before,
            behind,
            kind,
            sign,
            shown,
            start,
            left: Length::twips(left.clamp(-20_000, 20_000)),
            first: Length::twips(first.clamp(-20_000, 20_000)),
            font: (kind == SIGN && !font.is_empty()).then(|| font.to_owned()),
        })
    }

    /// Whether nothing stands before its paragraphs.
    pub(crate) fn is_silent(&self) -> bool {
        self.kind == NOTHING && self.before.is_empty() && self.behind.is_empty()
    }

    /// Whether its sign is a picture, which no list of a document has.
    pub(crate) fn has_picture(&self) -> bool {
        self.kind == PICTURE
    }

    fn has_sign(&self) -> bool {
        matches!(self.kind, SIGN | PICTURE)
    }

    fn level(&self, at: usize, around: &[Option<Stage>]) -> Level {
        let mut label = Vec::new();
        let own = kind(self.kind);
        if self.has_sign() {
            label.push(LabelPart::Text(self.sign.clone()));
        } else {
            label.push(LabelPart::Text(self.before.clone()));
        }
        if own.is_some() {
            let first = (at + 1).saturating_sub(self.shown.max(1).into());
            let has_number =
                |stage: &Option<Stage>| stage.as_ref().is_some_and(|own| kind(own.kind).is_some());
            for number in (first..at).filter(|&number| around.get(number).is_some_and(has_number)) {
                label.extend([LabelPart::Number(number as u8), LabelPart::Text(".".to_owned())]);
            }
            label.push(LabelPart::Number(at as u8));
        }
        // What stands behind a sign is not shown.
        if !self.has_sign() {
            label.push(LabelPart::Text(self.behind.clone()));
        }
        label.retain(|part| !matches!(part, LabelPart::Text(text) if text.is_empty()));
        Level {
            start: self.start.into(),
            kind: own.unwrap_or(NumberKind::None),
            after: if self.is_silent() { LabelEnd::Nothing } else { LabelEnd::Tab },
            chars: CharProps { font: self.font.as_deref().map(Into::into), ..CharProps::default() },
            paras: ParaProps { left: Some(self.left), first_line: Some(self.first), ..ParaProps::default() },
            label,
            ..Level::default()
        }
    }
}

impl Numbering {
    /// How many levels a file may have.
    const MOST: usize = List::MOST_LEVELS;

    /// The levels after how many there are: the number of each, and then what they are.
    pub(crate) fn levels(count: u8, bytes: &mut Bytes<'_>, set: u8) -> Option<Vec<Option<Stage>>> {
        let numbers = bytes.take(count.into())?;
        let mut levels = Vec::new();
        for (&number, record) in
            numbers.iter().zip(Records::new(bytes.0).filter(|record| record.kind == b'n'))
        {
            let number = usize::from(number);
            if number < Numbering::MOST {
                if levels.len() <= number {
                    levels.resize(number + 1, None);
                }
                levels[number] = Stage::of(&record, set);
            }
        }
        Some(levels)
    }

    /// Puts what they are of themselves in the place of levels that are not there. `most` is how many a version has.
    pub(crate) fn with_usual(mut self, most: usize) -> Numbering {
        self.levels.resize(self.levels.len().max(most), None);
        for (at, level) in self.levels.iter_mut().enumerate() {
            level.get_or_insert_with(|| Stage::usual(at));
        }
        self
    }

    pub(crate) fn list(&self) -> List {
        let level = |(at, stage): (usize, &Option<Stage>)| match stage {
            Some(stage) => stage.level(at, &self.levels),
            None => Level { kind: NumberKind::None, after: LabelEnd::Nothing, ..Level::default() },
        };
        List { levels: self.levels.iter().enumerate().map(level).collect(), ..List::default() }
    }
}

/// The numberings of a file of StarWriter 5, which has them in a stream of their own, and that of its headings.
pub(crate) fn numberings(records: Records<'_>, set: u8) -> (Vec<Numbering>, Option<Numbering>) {
    const MOST: usize = 10;
    let mut names = Names::default();
    let mut all = Vec::new();
    let mut headings = None;
    for record in records {
        match record.kind {
            b'!' => names = Names::of(&record),
            b'R' => all.extend(numbering(&record, &names, set).map(|own| own.with_usual(MOST))),
            // That of headings is in the record that says where they are numbered.
            b'0' => {
                let own =
                    record.split().and_then(|split| Records::new(split.rest.0).find(|own| own.kind == b'R'));
                headings = own.and_then(|own| numbering(&own, &names, set));
            }
            b'Z' => break,
            _ => {}
        }
    }
    (all, headings)
}

fn numbering(record: &Record<'_>, names: &Names, set: u8) -> Option<Numbering> {
    let mut split = record.split()?;
    let name = split.fixed.word().and_then(|name| names.get(name)).map(ToOwned::to_owned);
    let count = split.rest.byte()?;
    Some(Numbering { name, levels: Numbering::levels(count, &mut split.rest, set)? })
}
