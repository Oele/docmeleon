# Clearlook for OS/2

The reader opens Clearlook documents and templates with the extension `.ctx`. All 207 documents examined begin with `ce ce f6 00 64 00`. Many of the examples describe how their own cells, tabs, pictures and columns were set up. The user’s guide also shows the settings and their effect on the page. These documents provided the evidence for the reader. [Sources](../PROVENANCE.md)

## From file to page

Numbers have the low byte first. Offsets in this section are hexadecimal. Widths, heights and margins are in twentieths of a point.

| Offset in the file | Meaning |
|---|---|
| `0c`, `10` | Paper width and height |
| `14`, `18`, `1c`, `20` | Left, top, right and bottom margins |
| `24`, `28` | Extra horizontal and vertical offsets for two-sided printing |
| `2c`, `2e` | First printed page number and document language |
| `3f` | Number of sort orders for a merge template |
| `52`, `56` | Creation date, in days from the start of year 1, and seconds since midnight |

The sort orders begin at `176`. Each takes 61 bytes, or 96 when the byte at `3e` is set. Four-byte counts precede the lists of fonts, styles and pictures. A font entry contains a two-byte identifier and a 32-byte name. A style gives its size, identifier, name and formatting. Picture identifiers come first, followed by the length and bytes of each picture in the same order. Printer settings precede the first text area. One early document stored its fonts separately in each area.

An area has a 128-byte header starting with `40 00 02`. It gives the position, size, border and shading of the area and the pages where it appears. Byte 3 gives the page interval. The first and last pages at offsets 4 and 8 count from zero. The area holds rows, each with a count of cells, then a count of nested areas and their contents. The first area holds the main text. Separate areas after it hold notes.

A cell starts with `be be` and its header length, 128. Byte `15` gives the number of columns less one, `16` the width of one column and `2e` the gap. A cell can also have its own border, padding, shading and tab stops. The text of its columns follows consecutively. Formatting carries over from one text to the next within the cell.

## Text and formatting

Each text gives its byte length, its characters, then a count of eight-byte marks. A mark gives a four-byte character position, a three-byte value and a one-byte kind. Positions name bytes in this text. Characters use code page 850, with graphic signs at low values. A carriage return ends a paragraph. Byte `ff` stands for an object or field identified by marks at that position.

| Mark | Meaning |
|---|---|
| `00`, `02`, `03` | Font, RGB colour, size in hundredths of a point |
| `04`–`06` | Weight, width and slant of the font, position relative to the line, and effects such as underline and strikeout |
| `08`–`0a` | Line spacing, extra leading and alignment |
| `20` | A discretionary hyphen or a character at which a line must stay together |
| `30`–`3a` | Width, height, kind, format and value of an object or field, including note references |
| `50` | Page break. Value 1 means an explicit break, value 2 records where the text flowed onto another page |
| `51`–`54` | Tab position, the width before a right tab, indent and tab behaviour |
| `80`, `81` | Picture and style identifiers |

A named style overrides the character settings for the properties it defines. A style applied to part of a paragraph becomes a character style. A page number, file name or date that updates becomes a field. A fixed date becomes text in the document’s language. The reader matches a footnote reference to the cell whose first mark for a note has the same number. Embedded OS/2 bitmap arrays can hold the same image at several colour depths. The reader selects the highest depth it recognises.

## What survives conversion

Cells beside each other become table cells, with widths, borders and shading. A change in the number of columns in the main text starts a new section. Repeated areas above or below the main text become headers or footers, including distinct ones for the first, odd and even pages. The reader retains the original starting page number.

Clearlook also lets text flow around a frame anywhere on the page. The reader places single-page frames before or after the surrounding text. Frames side by side become cells of a table. Patterned shading becomes a shade of grey. Decorative borders, two-sided offsets, text spread by extra space between letters, and certain font weights and positions lose their precise appearance.

The reader reports text areas placed on no page, unreferenced notes, headers that change later than the first odd and even pages, missing pictures, and objects it cannot interpret. A merge field keeps its identifier as a field name. The reader reports the loss of markings that select text for a merge and of the sorting rules used by nine templates.

## Checks

All 207 distinct documents opened. The Word documents made from them passed schema checks on 941 parts. A separate reader compared counts of words in the source bytes with the converted body, notes, headers and footers. In 178 files the counts agreed directly. In 23 more, fixed dates supplied words or a header appeared in several header parts. Six files had words in unapplied text areas, unreferenced notes or a later header that the conversion reported as lost.

The sample set included the guide, letter and envelope templates, newsletters, labels and documents with footnotes. Fifty-two files contained 260 embedded pictures, all uncompressed bitmaps with 4 or 8 bits per pixel. All 260 were present in the converted Word documents. The original Clearlook program was unavailable for a page-by-page comparison.
