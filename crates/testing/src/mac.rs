/// The second part of a Macintosh file, with resources, those of a kind next to each other: the kind, the number, and what is in it.
pub fn resource_fork(resources: &[(&[u8; 4], u16, &[u8])]) -> Vec<u8> {
    let mut data = Vec::new();
    // The kinds, and of each kind its entries.
    let mut kinds: Vec<(&[u8; 4], Vec<u8>)> = Vec::new();
    for &(kind, number, bytes) in resources {
        if kinds.last().is_none_or(|last| last.0 != kind) {
            kinds.push((kind, Vec::new()));
        }
        let entry =
            [&number.to_be_bytes()[..], &[0xff; 2], &(data.len() as u32).to_be_bytes(), &[0; 4]].concat();
        kinds.last_mut().expect("a kind").1.extend(entry);
        data.extend((bytes.len() as u32).to_be_bytes());
        data.extend(bytes);
    }
    let mut list = ((kinds.len() - 1) as u16).to_be_bytes().to_vec();
    let mut at = 2 + 8 * kinds.len();
    for (kind, entries) in &kinds {
        list.extend(*kind);
        list.extend(((entries.len() / 12 - 1) as u16).to_be_bytes());
        list.extend((at as u16).to_be_bytes());
        at += entries.len();
    }
    list.extend(kinds.iter().flat_map(|(_, entries)| entries));
    let map = [&[0; 24][..], &[0, 28], &[0; 2], &list].concat();
    let places = [16, 16 + data.len(), data.len(), map.len()].map(|n| (n as u32).to_be_bytes());
    [places.concat(), data, map].concat()
}

/// A Macintosh file in MacBinary: what kind it is and which program made it, and both of its parts.
pub fn mac_binary(types: &[u8; 8], data: &[u8], resources: &[u8]) -> Vec<u8> {
    let mut all = vec![0; 128];
    (all[1], all[2]) = (1, b'a');
    all[65..73].copy_from_slice(types);
    all[83..87].copy_from_slice(&(data.len() as u32).to_be_bytes());
    all[87..91].copy_from_slice(&(resources.len() as u32).to_be_bytes());
    all[102..106].copy_from_slice(b"mBIN");
    for part in [data, resources] {
        all.extend(part);
        all.resize(all.len().next_multiple_of(128), 0);
    }
    all
}
