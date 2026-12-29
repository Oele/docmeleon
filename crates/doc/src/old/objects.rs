//! The pictures of the objects of other programs in files of Word 6 and 95. An object has a storage of its own, by its number, and
//! its picture is a stream there; the text only names the number. This was found by looking.

use std::borrow::Cow;

use docmeleon_core::{Budget, Error};
use docmeleon_packing::ole::Ole;

/// The storage with the objects.
const POOL: &str = "ObjectPool/_";
/// The streams with the head of the picture and with the picture.
const HEAD: &str = "/\u{3}PIC";
const PICTURE: &str = "/\u{3}META";

/// The picture of an object.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ObjectOf<'a> {
    /// The number of the object.
    pub id: u32,
    /// What is said of the size of the picture.
    pub head: Cow<'a, [u8]>,
    /// The picture, with 8 bytes before it.
    pub picture: Cow<'a, [u8]>,
}

/// Reads the pictures of all objects, in the order of their numbers, and says whether they are all there.
pub(crate) fn objects<'a>(ole: &Ole<'a>, budget: &mut Budget) -> Result<(Vec<ObjectOf<'a>>, bool), Error> {
    let (mut objects, mut is_whole) = (Vec::new(), true);
    let count = ole.names().count();
    budget.work(count)?;
    for name in ole.names() {
        let Some(own) = name.strip_prefix(POOL).and_then(|name| name.strip_suffix(PICTURE)) else { continue };
        let Ok(id) = own.parse() else { continue };
        // Each is looked for among all of them.
        budget.work(4 * count)?;
        budget.memory(size_of::<ObjectOf>() + 64)?;
        let Some(picture) = ole.stream(name, budget)? else { continue };
        let head = ole.stream(&format!("{POOL}{own}{HEAD}"), budget)?;
        is_whole &= picture.is_whole && head.as_ref().is_some_and(|head| head.is_whole);
        let head = head.map(|head| head.data).unwrap_or_default();
        objects.push(ObjectOf { id, head, picture: picture.data });
    }
    objects.sort_by_key(|object| object.id);
    Ok((objects, is_whole))
}
