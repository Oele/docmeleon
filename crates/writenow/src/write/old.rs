//! What is otherwise in WriteNow 2.2.

use super::*;
use crate::items::Placed;
use crate::old::MOST_BLOCK;

/// So many bytes a paragraph has at most, unless it is one picture: WriteNow 4 was seen to open one of 51,226 bytes, and it makes no
/// longer ones for WriteNow 2.2 itself.
pub(super) const MOST_PARAGRAPH: usize = 51_500;
/// A piece of a paragraph has a record for how it looks, and one of its own.
pub(super) const RECORD: usize = 24;
/// Room in a block for more than the longest thing in it.
const SPARE: usize = 1024;

/// A new block starts after so many letters, about as where WriteNow 4 cuts a long text.
const LETTERS: usize = 500;
/// More of them than a list of blocks has room for make longer ones.
const MOST_BLOCKS: usize = 5000;

/// How many bytes a letter is in a file.
pub(super) fn size(letter: u8) -> usize {
    if letter < 0xf0 { 1 } else { 2 }
}

pub(super) fn size_of_record(data: &[u8]) -> usize {
    RECORD + data.iter().map(|&byte| size(byte)).sum::<usize>()
}

impl Writer<'_> {
    /// There are none: text has the look of its style.
    pub(super) fn no_styles(&mut self) -> Styles {
        let document = self.document;
        self.numbers = vec![0; document.styles.len()];
        for _ in &document.styles {
            self.lose_all(What::Style, How::Dropped);
        }
        let plain = self.look_of(&document.default_chars);
        let (ruler, _) = self.ruler_of(&document.default_paras, 0, plain.size, self.frame);
        self.body = (plain, ruler);
        Vec::new()
    }

    /// A picture is whole there.
    pub(super) fn old_picture(
        &mut self,
        number: u16,
        size: [i64; 2],
        is_cut: bool,
        look: Look,
        out: &mut Vec<Piece>,
    ) -> Result<(), Error> {
        let bytes = self.picture_sizes.get(usize::from(number)).copied().unwrap_or(0);
        // A header or a note is one block.
        let before: usize = match self.out.kind {
            Kind::Main => 0,
            Kind::Band | Kind::Note => self.out.picture_bytes,
        };
        if before + bytes > MOST_BLOCK - SPARE {
            self.lose(What::Picture, How::Dropped);
            return Ok(());
        }
        self.out.picture_bytes += bytes;
        self.budget.memory(bytes)?;
        if is_cut {
            self.lose(What::Picture, How::Approximated);
        }
        let placed = Placed::whole(number, size.map(|n| n.clamp(1, 15_000) as u16));
        out.push(Piece::Picture { placed, look });
        Ok(())
    }

    /// The main text in blocks that are not too long.
    pub(super) fn in_blocks(&mut self, texts: Vec<Text>) -> Result<Vec<Text>, Error> {
        let letters = |items: &[Item]| -> usize {
            let of = |item: &Item| if let Item::Letters(letters) = item { letters.len() } else { 1 };
            items.iter().map(of).sum()
        };
        let all: usize = texts.iter().map(|text| letters(&text.items)).sum();
        self.budget.work(all)?;
        self.budget.memory(all + texts.iter().map(|text| size_of_val(&text.items[..])).sum::<usize>())?;
        let most = LETTERS.max(all / MOST_BLOCKS);
        let mut out = Vec::new();
        for text in texts {
            let Text { start, keep, height, items } = text;
            let all = letters(&items).max(1) as u64;
            let mut now = Text { start, keep, ..Text::default() };
            let (mut now_letters, mut now_bytes) = (0, 0);
            for paragraph in paragraphs(items) {
                let own = letters(&paragraph);
                let bytes: usize = paragraph.iter().map(|item| self.size_of_item(item)).sum();
                // What is kept on one page is in one block, if that can be.
                let is_full = now_letters >= most && !keep || now_bytes + bytes > MOST_BLOCK - SPARE / 2;
                if is_full && !now.items.is_empty() {
                    self.budget.memory(size_of::<Text>())?;
                    now.height = (u64::from(height) * now_letters as u64 / all) as u32;
                    out.push(std::mem::replace(&mut now, Text { keep, ..Text::default() }));
                    (now_letters, now_bytes) = (0, 0);
                }
                now_letters += own;
                now_bytes += bytes;
                for item in paragraph {
                    match (now.items.last_mut(), item) {
                        (Some(Item::Letters(last)), Item::Letters(more)) => last.extend(more),
                        (_, item) => now.items.push(item),
                    }
                }
            }
            now.height = (u64::from(height) * now_letters as u64 / all) as u32;
            out.push(now);
        }
        Ok(out)
    }

    /// How many bytes it is in a file, or less.
    fn size_of_item(&self, item: &Item) -> usize {
        match item {
            Item::Letters(letters) => letters.iter().map(|&letter| size(letter)).sum(),
            Item::Ruler(ruler) => RECORD + 4 * ruler.tabs.len(),
            Item::Picture(placed) => {
                self.picture_sizes.get(usize::from(placed.picture)).copied().unwrap_or(0)
            }
            _ => RECORD,
        }
    }
}

/// The paragraphs of a text, each with the return at its end.
fn paragraphs(items: Vec<Item>) -> Vec<Vec<Item>> {
    let mut out = Vec::new();
    let mut now = Vec::new();
    for item in items {
        let Item::Letters(letters) = item else {
            now.push(item);
            continue;
        };
        for line in letters.split_inclusive(|&letter| letter == b'\r') {
            now.push(Item::Letters(line.to_vec()));
            if line.ends_with(b"\r") {
                out.push(std::mem::take(&mut now));
            }
        }
    }
    if !now.is_empty() {
        out.push(now);
    }
    out
}
