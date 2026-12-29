//! A file: its head, the resources and the text.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error, Limits};
use docmeleon_packing::mac_resources::{Resource, resources};

/// How a file of WordPerfect Corporation starts, and how one of its word processor for the Macintosh goes on after the place of the
/// text.
const MAGIC: [u8; 4] = *b"\xffWPC";
const KIND: [u8; 2] = [1, 0x2c];
/// The head. After it come the resources, if there are any, up to the text.
const HEAD: usize = 16;

/// Whether the bytes start as a document of WordPerfect for the Macintosh does.
pub fn is_wordperfect(data: &[u8]) -> bool {
    data.starts_with(&MAGIC) && data.get(8..10) == Some(&KIND) && matches!(data.get(10), Some(2..=4))
}

/// A file, of which only the head is looked at; [`File::parts`] goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File<'a> {
    data: Cow<'a, [u8]>,
}

/// What is in a file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts<'a> {
    /// What stands before the text: the page setup, pictures, macros, styles.
    pub resources: Vec<Resource<'a>>,
    /// The text, for [`codes`](super::codes()).
    pub text: &'a [u8],
    /// The file does not go on up to its text.
    pub is_damaged: bool,
}

impl<'a> File<'a> {
    /// Takes a file, if it is one of WordPerfect for the Macintosh.
    pub fn parse(data: &'a [u8]) -> Result<File<'a>, Error> {
        if !is_wordperfect(data) {
            return Err(Error::NotThisFormat);
        }
        // Those that all of WordPerfect Corporation's files have for the one of a password.
        if data.get(12..14).is_some_and(|key| key != [0, 0]) {
            return Err(Error::Protected);
        }
        Ok(File { data: Cow::Borrowed(data) })
    }

    /// The bytes of the file.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.data.to_vec()
    }

    /// What is in the file. Resources that cannot be read are not among them.
    pub fn parts(&self, limits: &Limits) -> Result<Parts<'_>, Error> {
        let mut parts = Parts::default();
        let start = self.data.get(4..).and_then(<[u8]>::first_chunk).map(|bytes| u32::from_le_bytes(*bytes));
        let start = start.and_then(|start| usize::try_from(start).ok());
        if let Some(start) = start.filter(|&start| start >= HEAD)
            && let Some((before, text)) = self.data.split_at_checked(start)
        {
            parts.resources = resources(&before[HEAD..], &mut Budget::new(limits))?;
            parts.text = text;
        } else {
            parts.is_damaged = true;
        }
        Ok(parts)
    }
}

impl<'a> Parts<'a> {
    /// The resource of a kind with a number.
    pub fn resource(&self, kind: &[u8; 4], number: u16) -> Option<&'a [u8]> {
        self.resources
            .iter()
            .find(|resource| resource.kind == *kind && resource.number == number)
            .map(|resource| resource.data)
    }
}
