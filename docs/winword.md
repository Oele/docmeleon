# Word 1 and 2 for Windows

Word for Windows 1 (1989, with 1.1 of 1990) and 2 (1991) save files with the ending .doc that have nothing but the name in common with later ones. Word 6 came after them, with [a format of its own](word6.md). This library reads these files and does not
write them. `open` makes a document of them as of any .doc, and [doc.md](doc.md) says what becomes of each thing.

No description of the format was used. What stands below was found by looking at 795 files, with the open description of the format of Word 97 beside it and with what is known of [Word 3 to 5 for the Macintosh](macword.md), whose files are close
relatives. The sources are in [PROVENANCE.md](../PROVENANCE.md). The library makes the tables of an old file into those of Word 97 (`crates/doc/src/old/early.rs`), so all that comes after reads one format.

## The file

No OLE file: the head, the text, the pages with looks, the pictures and the tables stand one after another. Numbers have their lowest byte first.

| At | What |
|---|---|
| 0x00 | `9B A5` in Word 1, `DB A5` in Word 2 |
| 0x02 | The version: 33 in Word 1, 45 in Word 2. Nine files of 28, 29 and 30 are like those of 33 |
| 0x06 | The language. Word 2 says it by the numbers of Windows; Word 1 always says 2, which means nothing |
| 0x0A | Flags: 0x01 a template, 0x04 saved fast, 0x08 has pictures, 0x100 with a password |
| 0x18, 0x1C | Where the text starts and ends: it starts at 0x180 |
| 0x34 | How many characters the parts of the text have, in four bytes each: the text itself, footnotes, headers and footers, macros, comments |
| 0x58 | Where the tables are, and how long: four bytes and two for each |
| 0x132 in Word 1, 0x13E in Word 2 | The first page with looks of characters, the first one with looks of paragraphs, and how many there are of each: two bytes each |

The tables come in the order of Word 97. Word 2 has 38. Word 1 has 36: from the settings (31 in Word 97) on, they stand two places earlier. If a table of pages with looks names fewer pages than the head counts, the others follow the last one that it
names.

**Pieces** (33), if the file was saved fast, are as in Word 6.

**The names of fonts** (15): the length of all in two bytes, and then for each font a byte with the length of the rest, a byte on how wide its letters are and what they are like, in Word 2 its character set, and its name with a zero behind it.
**In Word 1 the numbers 0, 1 and 2 are Tms Rmn, Symbol and Helv, which no file names, and the table begins with number 3.**

**Titles** (32): the length of all in two bytes, and then texts with their lengths before them: nothing, the name of the template, the title, the subject, words to look for, the comment, the author, who saved it last.

**Settings** (31): bits in the first two bytes for headers of their own on even pages (0x01), for no single lines at the ends of pages (0x02) and for the lines before notes; in Word 1 the pages from 10 on, in two bytes each: the height, the width, the
margins at the top, the left, the bottom and the right, the room for binding, and then the distance of usual tab stops. In Word 2 that distance stands at 10, and each section says what its pages are like.

## Text

One byte for each character, in the character set of its font, or else in that of Windows for the language. A paragraph ends with the two characters 0x0D and 0x0A, of which the second one counts, and a cell with 0x0D and 0x07. Text that came from
another system can have one of them alone: 0x0A alone ends a paragraph, and 0x0D alone a line. The others are as in Word 97: 0x09, 0x0B, 0x0C, 0x1E and 0x1F, 0x13 to 0x15 around fields, and with the bit for special characters 0x01 a picture,
0x02 the number of a note and 0x05 a comment.

Fields, places with names, notes and headers are kept as in Word 6, but for the table of the notes' marks and that of the starts of places, which have two bytes for each. The mark that somebody gave a note of their own is not said to end anywhere: it is
taken to end where the looks change, at a space, or where the next one starts.

## Looks

The pages have 512 bytes, as in Word 4 for the Macintosh.

**Characters.** After a byte with the length comes a row of bytes that ends where all the others are zero. **A bit turns over what the style says**, so bold in a bold style is not bold.

| In Word 2 | In Word 1 | What |
|---|---|---|
| 0 | 0 | From the lowest bit on: bold, italic, taken out, outlined, the code of a field, small capitals, capitals, hidden. In Word 1 0x04 is struck through |
| 1 | 1 | 0x01 put in, 0x02 a special character; in Word 2 0x04 struck through, 0x08 an object |
| 2 | 1 | What of the rest is said. Word 2: 0x01 colour, 0x02 font, 0x04 size, 0x08 line below, 0x10 place, 0x20 spacing, 0x40 language. Word 1: 0x04 colour, 0x08 font, 0x10 size, 0x20 line below, 0x40 place, 0x80 spacing |
| 4, 5 | 2, 3 | The number of the font |
| 6 | 4 | The size in half points |
| 10 | 5 | How far it is raised or lowered, in half points |
| 8 | 6 | How much wider the letters stand, in quarters of a point; 57 to 63 are 7 to 1 closer |
| 9 | 7 | The colour in the lower bits (five in Word 2, four in Word 1), the kind of line below in the upper ones |
| 12, 13 | | The language |
| 14 to 16 | 8 to 10 | Where the picture is |

**Paragraphs.** Half the length in a byte, the style in a byte, six bytes on the height of the lines, and then changes: a code of one byte with its operand. The codes are those of [Word 4 and 5 for the Macintosh](macword.md), and:

- Word 1 has the lines around paragraphs as the Macintosh has them (0x1E to 0x23). In Word 2 they are 0x26 to 0x2B, and such a line has its two bytes as in Word 6, as have the grounds (0x2F).
- 0x2D is the height of a frame, 0x30 and 0x31 its distance to the text, 0x24 that in Word 1.
- The cells of a row are 0x98 in Word 1 and 0x9A in Word 2, with ten bytes for each. **The end of the last one is cut off where all that follows is zero.** In Word 2 0x9B are the grounds.
- What a section says of its paper has the codes of Word 97's own, with 0x6C added to their lowest nine bits; 0x86, where the text stands on the page, and 0x89, turned paper, have one byte.

**Styles** (1): as in Word 5 for the Macintosh. The numbers of Word's own are 255 for text with an indent, 246 to 254 for headings 9 to 1, 245 and 244 for footnotes and their marks, 243 and 242 for headers and footers, 241 for the heading of an
index, 240 for the numbers of lines, 233 to 239 for the index, 225 to 232 for contents, 224 and 223 for comments and their marks. One of the user's own without a name was thrown away, and is left out.

## Pictures

As in Word 6. The head of a picture has 58 bytes in Word 2 and 46 in Word 1. It is a metafile (8), a bitmap (99) or the name of a TIFF file outside of the document (98), of which the name alone is there.

## On what this rests

On 795 files of others, on 2026-12-29: 450 of Word 2 and 345 of Word 1, all from discs of the 1990s; 779 of them are different. All are read but one, which has a password. 584 of them without a loss. What is lost, and told:

- frames that stand at a place of their own, which become plain paragraphs (84 files), and large first letters, which join their paragraph (43),
- text that stands in the middle of a page or is spread over it (61),
- fields such as those of forms (56), and objects of which only the picture is kept (37),
- what somebody took out (10) and comments (8).

Nine files are damaged.

- **Words:** beside the text that LibreOffice 26.2 makes of 234 files, 136 have the same words, and in 184 less than one in a hundred differs. All others were looked at: Hungarian and Russian letters, the names of files in fields, footnotes with marks
  of their own, and fields that LibreOffice does not find. There the file says what this library gives.
- **Looks:** compared with those of the same files, paragraph by paragraph. LibreOffice does not give paragraphs the looks of their styles and reads those of characters in Word 1 wrongly, so it is a witness only for what a text itself says. The kinds of
  differences were looked at in the bytes of some files. For the bits of characters there are better witnesses: sample documents whose text names the looks that it has.
- **Written:** 779 in the twelve formats that this library writes. As .doc, .docx, OpenDocument text, RTF and WriteNow all or all but two have their words when they are read again; the others have no place for some characters.
- **Damage:** 77,700 damaged copies did no harm.

Not tested: Word itself. The text of macros is not read. Files for the Far East were not found.
