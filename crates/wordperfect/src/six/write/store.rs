//! The packets of a file that is being written.

use std::borrow::Cow;
use std::collections::HashMap;

use docmeleon_core::{Budget, Error};

use crate::six::codes::{Code, codes};
use crate::six::file::{HAS_CHILDREN, HAS_TEXTS, Packet};

/// The flag of a packet that is in use, even if no code names it.
pub(super) const IS_IN_USE: u8 = 8;

#[derive(Default)]
pub(super) struct Store {
    all: Vec<Packet<'static>>,
    /// The numbers of those that are in the file once, whatever names them.
    known: HashMap<(u8, Vec<u8>), u16>,
}

impl Store {
    /// Puts a packet in the file and gives its number. With more than there are numbers for, the file is not made.
    pub(super) fn add(&mut self, packet: Packet<'static>) -> u16 {
        self.all.push(packet);
        u16::try_from(self.all.len()).unwrap_or(0)
    }

    /// The number of a packet with these data, which is put in the file if it is not there.
    pub(super) fn once(&mut self, kind: u8, flags: u8, data: Vec<u8>) -> u16 {
        if let Some(&number) = self.known.get(&(kind, data.clone())) {
            return number;
        }
        self.known.insert((kind, data.clone()), u16::try_from(self.all.len() + 1).unwrap_or(0));
        self.add(Packet { kind, flags, data: Cow::Owned(data), ..Packet::default() })
    }

    /// The same for one that names others.
    pub(super) fn parent(&mut self, kind: u8, children: &[u16], data: &[u8]) -> u16 {
        self.once(kind, HAS_CHILDREN | IS_IN_USE, with_children(children, data))
    }

    /// A style for a kind of text, with these codes.
    pub(super) fn style(&mut self, kind: u8, codes: &[u8]) -> u16 {
        /// Where the text of a style starts in its data, and what comes before it: that it is one of the program's own, that it
        /// goes on until the end, and the number of its name, twice.
        const START: u32 = 40;
        let number = 0x80 | kind;
        let mut data = vec![4, 0];
        data.extend(START.to_le_bytes());
        data.extend((codes.len() as u32).to_le_bytes());
        data.extend([0; 12]);
        data.extend([1, 0x12, 2, 0, 0x24, 0, number, 0, 0, 0, number, 0, 0, 0]);
        data.extend(codes);
        let data = with_children(&[0], &data);
        self.once(super::packets::STYLE, HAS_CHILDREN | HAS_TEXTS | IS_IN_USE, data)
    }

    /// The packets, of which each says how often codes and other packets name it.
    pub(super) fn finish(mut self, text: &[u8], budget: &mut Budget) -> Result<Vec<Packet<'static>>, Error> {
        let mut uses = vec![0u16; self.all.len()];
        let mut count = |number: u16| {
            if let Some(uses) = usize::from(number).checked_sub(1).and_then(|at| uses.get_mut(at)) {
                *uses = uses.saturating_add(1);
            }
        };
        let texts = self.all.iter().flat_map(Packet::texts);
        for text in texts.chain([text]) {
            budget.work(text.len())?;
            for (_, code) in codes(text) {
                if let Code::Group(group) = code {
                    (0..group.packets.len() / 2).for_each(|i| count(group.packet(i)));
                }
            }
        }
        self.all.iter().flat_map(Packet::children).for_each(&mut count);
        for (packet, uses) in self.all.iter_mut().zip(uses) {
            packet.uses[0] = uses.max(1);
        }
        Ok(self.all)
    }
}

/// Data after the numbers of other packets.
fn with_children(children: &[u16], data: &[u8]) -> Vec<u8> {
    let mut all = (children.len() as u16).to_le_bytes().to_vec();
    all.extend(children.iter().flat_map(|child| child.to_le_bytes()));
    all.extend(data);
    all
}
