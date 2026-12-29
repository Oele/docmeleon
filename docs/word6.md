# .doc of Word 6 and 95

Word 6 (1993) and Word 95 save files with the same ending as later versions, and with another format inside. This library reads them and does not write them. `open` makes a document of them as of any other .doc, and
[doc.md](doc.md) says what becomes of each thing.

There is no open description of this format. The one that Microsoft gave to makers of programs says that it is confidential, so it was not used. What stands below was found by looking at 262 files, with the open description of
the format of Word 97 beside it, and by changing one thing at a time in small files and seeing what LibreOffice makes of them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

The library makes the tables of an old file into those of Word 97 (`crates/doc/src/old.rs`), so all that comes after reads one format.

## The file

An OLE file, in which one stream counts: `WordDocument` has the text, the tables, the pages with looks, and the pictures. Numbers have their lowest byte first.

| At | What |
|---|---|
| 0x00 | `DC A5`. Versions for the Far East have `97 A6` or `99 A6` |
| 0x02 | The version: 101 for Word 6, 104 for Word 95 and for Word 6 on the Macintosh |
| 0x06 | The language of the program |
| 0x0A | Flags: 0x0004 saved fast, 0x0100 with a password, 0x1000 text with two bytes for each character |
| 0x14 | The character set: 0 for that of Windows, 256 for that of the Macintosh |
| 0x18, 0x1C | Where the text starts and ends |
| 0x34 | How many characters the eight parts of the text have, as in Word 97 |
| 0x58 | Where the first 38 tables are, and how long: two numbers of four bytes each. They come in the order of Word 97, to which the numbers below refer |
| 0x18A | The first page with looks of characters, the first one with looks of paragraphs, and how many there are of each: two bytes each |
| 0x192 | The tables from number 38 on |

Tables that are as in Word 97: footnotes and endnotes with their texts (2, 3, 46, 47), fields (16 to 18, 48, 57, 59), starts and ends of places with names (22, 23), and the settings (31), which end after 84 or 88 bytes. A few files have 408
bytes of settings.

Tables that are not:

- **The pieces of the text** (33) are there only if the file was saved fast. Else the text is in one piece.
- **The pages with looks** (12, 13) have numbers of two bytes. In 72 files the table names the first page only, though there are more: then the others follow it, as many as the head says.
- **Headers and footers** (11): Word 97 has six texts for each section, of which some are empty. An old file has only those that the section says to have, in a byte with a bit for each (code 0x99), in the same order. Before them come the
  lines between text and notes, for which the second byte of the settings has the bits. One more text comes last.
- **Names of places** (21): the length of the table in two bytes, then each name with its length in a byte.
- **Fonts** (15): the length of the table in two bytes. Then for each font a byte with the length of the rest, a byte as in Word 97 on how wide its letters are and what they are like, its weight in two bytes, its character set, where the name of
  a font in its place starts, and the names in bytes, with a zero after each.
- **Styles** (1): the same as in Word 97, but for names, which have a byte for their length and one for each letter. A style begins where the one before it ends, also at an odd place.

## Text

A character has one byte, in the character set of its font: that of a Greek or Russian font, or else that of the file, which is that of Windows for the language of the program, or that of the Macintosh. A font may say to be of the Macintosh in a file of
Windows; this means nothing. One that says to have the usual letters can have a name that tells of others, as "Arial Cyr". Text itself can say (code 0x49) that it is of the other system. Japanese text in a font for it has two bytes for some characters, which count as two characters.

Files of versions for the Far East have two bytes for each character: those of the same character sets, the first of which is the upper one. The other half of a character with one byte is zero or a space.

## Looks

The pages have 512 bytes, as in Word 97. For paragraphs each entry has 7 bytes: the place of what is said, and six bytes on the height of lines. What is said begins with half its length in a byte, and the style in two bytes. If its length is odd, a
zero stands at the end.

A change has a code of one byte. The codes come in the order of those of Word 97. Take the lowest nine bits of a code of Word 97, and add:

| For | Add | Such as |
|---|---|---|
| Paragraphs | 2 | 0x2403, alignment: 0x05 |
| Characters, below 0x30 | 0x41 | 0x6A03, the place of a picture: 0x44 |
| Characters, from 0x30 on | 0x20 | 0x0835, bold: 0x55 |
| Sections, below 3 | 0x83 | 0xD202, the numbers of headings: 0x85 |
| Sections, from 3 on | 0x85 | 0xB01F, the width of the page: 0xA4 |
| Rows of tables | 0xB6 | 0xD608, the cells: 0xBE |

What a code changes, and what it can be changed to, is as in Word 97, but for this:

- The place of a picture (0x44) has its length before it, and so has a sign (0x4A), whose code has one byte.
- 0x5D is the font of all text. The language is 0x61.
- Text is raised or lowered (0x65) in two bytes.
- A line (0x26 to 0x2B; six of them in 0xBB) has two bytes: 3 bits for its width, in steps of ¾ point, where 6 is dotted and 7 dashed; 2 bits for its kind: none, single, thick, double; a bit for a shadow; 5 bits for its colour, and 5 for its room to
  the text in points. If all bits are on, it says nothing.
- A cell (in 0xBE) has 10 bytes: two for whether it is joined with the one before it, and four lines.
- Files in Hebrew have codes for text from right to left, and before the operand of each its length: 0x40 for paragraphs, 0x4F for text, 0x6F and 0x70 bold and italic, 0x71 the font, 0x73 the colour, 0x74 the size, 0xB3 and 0xB5 for sections. They
  were known by the codes for other text that stand beside them in the same styles.

The settings know the switches for the layout that are up to 0x000800, and 0x010000, 0x020000, 0x040000, 0x080000 and 0x200000; the others came later. Text was always measured as the printer has it, which later versions have a switch for.

## Numbers of paragraphs

There are no lists. A paragraph or its style says on which level it is (0x0D) and what its number looks like (0x0C, 52 bytes, as in Word 97 but with a byte for each letter), and nothing says which numbers
belong together. This library makes lists of them, one for each look, and an item says its number where the list goes on otherwise.

| Level | What it is |
|---|---|
| 0 | No number, also where the style has one |
| 1 to 9 | A level of headings or of a list with levels. It can have the numbers of the levels around it before its own, each with its own text around it |
| 10 | A number by itself |
| 11 | A sign, whatever kind of number is said beside it |
| 12 | Nothing is shown, and the count goes on behind it |

When a count goes on, and how that is known:

- A paragraph without a number ends a count, also an empty one, and the next one starts at the first number that it says itself. If the count
  goes on, what it says as its first number holds nothing. In files Word keeps such a first number where a list was taken up again, and
  it is the one that comes out by this rule.
- Signs do not end a count. One text says "steps 1 and 2 above" of items with five signs between them.
- A number that looks otherwise, by its kind or the text around it, starts a new count: "1.", "a)", "b)", "2)", where the last one says that it starts
  at 2. Other letters make no difference.
- Headings, which are the styles for them and those made of these, are counted through the whole text: 53 references and a contents page
  with 36 lines that Word filled in itself have the same numbers as this library gives. A section can say that they start again; that is in the
  description, and no file at hand does it.
- A level that has had no item has its first number after an item of a deeper one: after 1.1.1 comes 1.2. That is so in later versions of Word, and no
  file of these at hand has it.
- Other paragraphs with levels end at one without a number, as simple ones do. That is a guess from five lists in one file.
- In a table numbers go down the columns, as the description of RTF says, and no file at hand has them there. With numbers in more than one
  column Word would go on from the one into the next; here each column starts at its own first number, and that is told.
- In a file of Word 6 the text around the number of a level stood four bytes too early. That is understood.

A number in the middle or at the end of its room stands at the start of it here, and that is told. What follows is a tab if the text starts at a
distance from the start of the number, and a space if it does so from its end. The paragraph says itself where it stands.

LibreOffice 26.2 counts otherwise in places, against the text of the documents: it starts again after signs, goes on where the look changes or
where the number is in the style, shows numbers where a level has signs, and numbers headings whose style says that they have none.

## Pictures, objects and drawings

- **Pictures** stand in the stream with the text, at the place that the character says. The head is that of Word 97, but it ends after 58 bytes, as each of its four lines has two bytes and not four. Then comes the picture as it is: a
  metafile (kind 8) without the header that says its size, or a bitmap for one kind of screen (kind 99), whose size stands in the head. What is cut off is said in the head, and the scale is of what is left.
- **A picture of a Macintosh** has a metafile with a cross before it, by the description of 2007. None of the files has one, so that this is not tested on a real one.
- **Objects:** the character of the picture says that it is an object (code 0x4b), and gives its number in the place of a place. The object is the storage `ObjectPool/_` with that number, in decimals. In it `\3META` has 8 bytes and then
  the metafile, and `\3PIC` is a head of 76 bytes with numbers of four bytes: the size in twips at 20, the scale at 44, and from 52 on what is cut off at the left, the top, the right and the bottom.
  That the left comes first is seen in a file; the order of the others is that in the head of other pictures.
- **Drawings** are the tables 38 (of the text) and 39 (of headers), with the numbers of Word 97. An item has six bytes: the place of the drawing in the stream, and how many boxes with text are in it. The tables 56 and 58 have the places of
  these texts: first those of the first drawing, and in a drawing in the order in which the boxes are there. One text more ends the table.
- **A drawing itself** has a head of ten bytes, of which the second word is its length. Its parts follow each other, each with its kind and its length first: 0 a group, with parts of its own, 1 a line, 2 a box with text, 3 a rectangle,
  4 an ellipse, 6 a line with corners, 7 a box with text and a pointer, 8 the end of a group. Only the texts are read; the rest is left out, and told.
- **Fields of forms** have their data at the place of a picture, with code 0x47. Behind the head come, in two bytes, what it is (bits 0 and 1: 1 a box to check, 2 a list) and its state (bits 2 to 6, where 25 is that nothing was chosen); at 8 its name,
  with its length in a byte and a zero behind it; and then what it was made with. This is seen in lists; none of the files has a box to check.

## On what this rests

On the open description of the later format, and on 263 files from discs of the 1990s and public repositories, on 2026-12-29: 155 of Word 6, 100 of Word 95 and 8 of Word 6 on the Macintosh. Of these 36 were saved fast, and 5 are of versions
for the Far East. 262 are read, 198 of them without a loss; the other one has a password. What is lost, and told: paragraphs that stand at a place of their own (30 files), drawings and objects without a picture (15), text of boxes and objects of which only
the picture is kept (27), and fields such as those of forms (14).

- **Words:** beside the text that LibreOffice 26.2 makes of them, 204 have the same words. The others were looked at: numbers of lists (see above), texts of boxes that LibreOffice leaves out of a text, letters in fonts of signs, dates of today, and
  Japanese and Macintosh letters that LibreOffice has wrong.
- **Pages:** as .docx in LibreOffice, beside the old file in LibreOffice, 47 have each word in the same place. In 115 the section says no margins; LibreOffice then takes its own, and this library those that the description says. Of the other 100 about
  twenty-five were looked at: numbers of pages in a frame, drawings, numbers of lists, and places where LibreOffice gives an empty paragraph the size of the one before it, or the last item of a list another indent, though the file says the same as before.
- **Written:** all 262 as .doc, .docx, OpenDocument text and RTF, and read again with all their words. The .docx files are as the schemas of the standard want them.
- **Damage:** 5,280 damaged copies did no harm.

Not tested: Word itself. No file has a picture of a Macintosh, a box to check in a form, or numbers in a table, so these rest on the description alone.
