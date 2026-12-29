# Word 1 for the Macintosh, and Write for the Atari ST

Word 1 for the Macintosh, of the middle of the 1980s, and Microsoft Write for the Atari ST save files of the same format. It is that of [Word for DOS](dosword.md) with the numbers the other way round, so the same code reads them, in
`crates/dosword`. This library reads these files and does not write them. [Word 3](macword.md) has another format.

There is no description of this format that we know of. What stands below was found by looking at 214 documents, with Microsoft's description of the format of Word for DOS beside it. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A row of pages of 128 bytes: a head, the text, the pages that say how its characters look and how its paragraphs stand, the places of footnotes, how the divisions look, a table of divisions and one of printed pages.

| At | What |
|---|---|
| 0x00 | `FE 32` |
| 0x02 | 0 for a document. 1 is a glossary and 3 what a printer can do; these are refused |
| 0x04 | `AB 00`, and then eight bytes of 0 |
| 0x0E | Where the text ends, in four bytes; it starts at 0x80 |
| 0x12, 0x14, 0x16, 0x18, 0x1A, 0x1C | The page where the paragraphs' looks start, and those of the footnotes, the divisions' looks, the divisions, the printed pages and what follows |
| 0x40, 0x44 | How long the text is. A few files do not say it |

Next to Word for DOS:

- a number has its highest byte first;
- of things that are one bit, the first is the highest bit of a byte and not the lowest. A number of more bits is not turned round;
- there are no style sheets. A bit says of most text that it has the usual style, but what else is said of it holds;
- pictures are in the text, each in a paragraph of its own: a number that says how many points it is to the right, four bytes of 0, and a picture of QuickDraw;
- a paragraph of the Macintosh ends with a carriage return. On the Atari there is a line feed after it. That is how the two are known from each other.

What is said of characters: 0 the bit for the style; 1 bold (0x80), italic (0x40) and six bits of the font; 2 the size in half points, 24 if nothing is said; 3 underlined (0x80), struck through (0x40), underlined twice (0x20), capitals (0x0C), not a letter (0x02), hidden (0x01); 4 three more
bits of the font (0xE0), outline (0x10), shadow (0x08); 5 how much higher in half points.

What is said of paragraphs: 1 alignment (0xC0), all on one page (0x20), on one page with the next (0x10); then two bytes each for the right indent (4), the left one (6), the first line (8), the line spacing (10), the room above (12) and below (14); 16 where it is a header or a
footer (four bits as in Word for DOS: 0x10 below, 0x20 on odd pages, 0x40 on even ones, 0x80 on the first one) and whether it is a picture (0x08); from 22 on tab stops of four bytes: the place, three bits for the kind and three for the leader.

What is said of divisions is as in Word for DOS up to the number of the page, with other usual values: headers and footers are three quarters of an inch from the edges.

## What is read

| In the file | In the document |
|---|---|
| Text of the Macintosh | The letters of Mac OS Roman, and what the fonts Symbol, Zapf Dingbats and Chicago show for some codes |
| Text of the Atari ST | The letters that it had. The last code, a line above, is what Write has for a space where no line ends |
| Fonts, by number | Apple's names on the Macintosh. The three that Atari sold, Swiss, Dutch and Typewriter, are Helvetica, Times and Courier, after which they were drawn. Another number is New York or Helvetica, and that is told once for each |
| Bold, italic, underlined once or twice, struck through, outline, shadow, capitals, hidden, size | The same |
| Raised and lowered letters | Superscript and subscript |
| Indents, alignment, room above and below, tab stops with their leaders, what stays on a page | The same |
| Line spacing | None if it is 0, and else exactly as said |
| Headers and footers, on the pages that they are for | The same. Their edges and their tab stops count from the edge of the paper |
| Divisions, with their paper, columns and page numbers | Sections |
| Footnotes, and those at the end of a division | Footnotes and endnotes |
| Pictures | Pictures of QuickDraw, as large as they say |

## What is not known

- What the Atari's Write says with 0x44 of a division; nearly all its files have it. In Word for DOS one of the bits is for numbers of lines, but there is no sign that these files have any.
- What names the other numbers of fonts had. Every Macintosh had its own from 128 on.
- What Word 1 did with text that is higher than its line spacing.
- Whether text in capitals has smaller ones for its small letters: of the two bits both are set in all files that have it. It is read as small capitals.

## On what this rests

On 2026-12-29:

- 214 documents of others, 123 of the Macintosh and 91 of the Atari, are read; 165 of them without any loss. In the others it is mostly a font whose number says nothing (30), or damage (15): somebody changed the ends of lines, so that all pages moved. Their text is read.
- LibreOffice 26.2 opens 203 of them. Of 134 it has the same words. In the others it shows a picture as text, or takes the letters of the Atari for those of the Macintosh.
- Saved in twelve other formats they keep their words; Word for DOS and WordStar have "TM" for the sign of a trade mark. 12,840 damaged copies did no harm.

Not tested: the two programs themselves.
