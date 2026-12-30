//! Files of Dagesh and Accent, made here.

#![allow(dead_code, reason = "not every test needs all of it")]

use std::collections::HashMap;

/// What most files begin with. The fonts: 1 of the West, 2 of Hebrew, 3 with signs, 4 of Russian.
pub(crate) const START: &str = "<VER Maker of this, Accent for Windows, Version 2.0>\r\n";
pub(crate) const HEAD: &str = "<FTNUM 1 22 Arial>\r\n<FTNUM 2 27 David>\r\n<FTNUM 3 29 Wingdings>\r\n\
    <FTNUM 4 24 Times New Roman>\r\n<DHM IN><BIDILAYU><DD L>\r\n<TBDEF 0.5><SAP 1><PAPER 9><ORIENT P><PAW 8.5>\
    <PAH 720><TM 72><BM 54><LM 1.25><RM 1><HDD 36><FTD 30><COLS 1><COLW 1 6.25><LINEBETCOL 0>\r\n";
/// The styles that nearly all files have.
pub(crate) const STYLES: &str = "<DMP NormalPar><P><AS><QS><IFL 0><INFN 1><IL 0><IR 0><ALS><SPB 0><SPA 0><BORD 0 >\
    <TB0></B></I></U></S></H><FT 1><SZ 12><COLORF DEFAULT><COLORB DEFAULT><POS 0><EXPAND 0><BR>\
    <LANG 0xae160304><DIRA></DM>\r\n<DMC NormalChar></DM>\r\n";

/// The bytes of a text: letters up to U+00FF as they are, and those of Hebrew and Russian in the sets of Windows.
pub(crate) fn bytes(text: &str) -> Vec<u8> {
    let byte = |c: char| match c {
        'א'..='ת' => c as u32 - 'א' as u32 + 0xe0,
        'А'..='я' => c as u32 - 'А' as u32 + 0xc0,
        _ => c as u32,
    };
    text.chars().map(|c| u8::try_from(byte(c)).expect("a letter that the tests have")).collect()
}

/// A file with this in its one section.
pub(crate) fn file(text: &str) -> Vec<u8> {
    whole(STYLES, &format!("<SECT><HDROFF><FTROFF>{text}</SECT>"))
}

/// A file with these styles and sections.
pub(crate) fn whole(styles: &str, sections: &str) -> Vec<u8> {
    bytes(&format!("{START}<FILEFORMAT 0 4>\r\n{HEAD}{styles}{sections}"))
}

/// The same file, packed.
pub(crate) fn packed(file: &[u8]) -> Vec<u8> {
    let at = file.windows(4).position(|four| four == b"\r\n<F").unwrap() + 2;
    let end = at + file[at..].iter().position(|&byte| byte == b'>').unwrap() + 3;
    let mut table: HashMap<Vec<u8>, usize> = (0..256).map(|n| (vec![n as u8], n)).collect();
    let mut codes = Vec::new();
    let mut piece: Vec<u8> = Vec::new();
    for &byte in &file[end..] {
        let longer = [&piece[..], &[byte]].concat();
        if table.contains_key(&longer) {
            piece = longer;
            continue;
        }
        codes.push(table[&piece]);
        if table.len() < 8191 {
            table.insert(longer, table.len());
        }
        piece = vec![byte];
    }
    codes.extend(table.get(&piece));
    codes.push(8191);
    let mut out = [&file[..at], b"<FILEFORMAT 2 3>\r\n"].concat();
    let (mut bits, mut count) = (0usize, 0);
    for code in codes {
        bits = bits << 13 | code;
        count += 13;
        while count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    if count > 0 {
        out.push((bits << (8 - count)) as u8);
    }
    out
}

/// A picture of Windows with one line in it.
pub(crate) fn metafile() -> Vec<u8> {
    let words: [u16; 17] = [1, 9, 0x300, 17, 0, 0, 5, 0, 0, 5, 0, 0x20c, 100, 200, 3, 0, 0];
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// The tag of such a picture, half an inch wide and an inch high, with what the program puts before and behind it.
pub(crate) fn picture(data: &[u8]) -> Vec<u8> {
    let head = [0u16, 0, 720, 1440, 8, 1270, 2540, 0].map(u16::to_le_bytes).concat();
    let tag = format!("<FLD GRAPHIC WMF {} ALT \"A line\" ALIGN bottom>\r\n", data.len() + 2);
    [tag.as_bytes(), &head, data, &[0; 2]].concat()
}

/// A picture of two dots by one, black and white, in the other kind.
pub(crate) fn bitmap() -> Vec<u8> {
    let head = [30u16, 15, 0, 2, 1, 2, 0x101, 0, 0].map(u16::to_le_bytes).concat();
    [&b"<GRAPHIC BMP 2>\r\n"[..], &head, &[0x40, 0]].concat()
}
