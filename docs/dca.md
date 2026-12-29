# DCA/RFT

What a document in the revisable form of IBM's Document Content Architecture is made of, and what this library makes of it. This is how DisplayWrite for DOS, OS/2, the AS/400 and the System/370 and the other word processors of IBM gave their documents to each other from 1983 on, and many programs of others wrote it too, also on the Macintosh. Files have the names `.rft`, `.rf` and `.dca`. The library reads them and writes none.

It does not read the files that DisplayWrite keeps for itself (`.doc`, `.txt`), nor the final form (DCA/FFT, `.fft`), which only tells a printer what to do.

IBM published the format. What stands here is from its description of 1983 and from 43 documents of the time, the last of 1994: those have codes that came later. Two of them were made by IBM to test programs, and show each code beside its name; a third shows what DisplayWrite 4 and 5 can do. What is marked with *probably* rests on few of them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is a row of fields. A field starts with its length in two bytes, high byte first and with these five bytes in it, a class, a type, and a byte that is 0. All that is no text is in binary numbers, high byte first; lengths are in 1440ths of an inch.

| Field | What |
|---|---|
| `e1 03` | What comes now holds for the whole document |
| `e2 05` | The table of letters (2), the number of the dictionary (19), the number from which on units hold the text of notes (21) |
| `e2 01`, `e2 02` | The primary and the alternate format: how pages and lines are |
| `e5 01`, `e5 04` | Where the header and the footer are, and whether they are on the first page |
| `e8 01` to `e8 06` | The header for all pages, odd ones and even ones, and the footer for each |
| `e1 04` | A unit of text begins, with its number in six figures. It is a page as it was when the program last made pages |
| `e2 04` | A format for this unit and those after it |
| `e3 01`, `e3 02`, `e3 03` | The primary format from here on, the alternate one, or the last of the two that was named |
| `e8 07` | Text |
| `e8 08` | A picture or something else that is no text |
| `e1 06` | The end |

A format is made of fields again:

| Field | What |
|---|---|
| `e5 07` | The paper (4 its width, 6 its height), and the foot of the first line on the first page (8) and on later ones (10), and of the last (12) |
| `e5 08` | The number of the page (0; none means that it goes on), and 1 at 4 for Roman figures |
| `e6 01` | Lines: the font (2 its number, 4 how wide its letters are, 6 of which kind it is), the table of letters (9), the margins (11, 13, both from the left of the paper), from line to line (15) times halves of a line (17), whether a program may end lines elsewhere (18), how much may be missing at their end (20), how they are aligned (23), numbers beside them (24), the colour (27) |
| `e6 02` | Tabs: 1 if they are in 1440ths of an inch and 0 if they are in letters, and for each its kind (0 left, 1 at a point, 2 at a comma, 3 in the middle, 4 right, 5 at a colon) and its place, where 1 is the left margin. Some programs leave out the first byte |

## The text

Letters are in EBCDIC, most in code page 500 or 37. Page 256 is that of older programs, and 259 has signs, lines and Greek letters. Bytes below 40 are codes:

| Code | What |
|---|---|
| `05`, `39` | A tab, and one after which the lines of the paragraph start there |
| `06`, `33` | The end of a line, which nobody may move |
| `15` | The end of a line, which a program may move |
| `25`, `0d` | One line down, and back to the start of the line |
| `3a`, `0c` | A new page, and the end of a unit, which is none |
| `16`, `1a`, `36` | Back by a letter, a 60th of an inch, a figure: what comes next is printed over it, or the line begins there |
| `23` | A line below the word before this |
| `09`, `38` | Half a line up, half a line down |
| `2f`, `3f` | The printer waits; a letter that could not be had |

Longer codes begin with `2b`, a class, the length from there on, and a type. These are read:

| Code | What |
|---|---|
| `d1 01`, `d1 05`, `d4 13` | The table of letters, the font, the usual font |
| `d1 15` | One letter of another table |
| `d1 75` | The colour (1 blue, 2 red, 3 pink, 4 green, 5 turquoise, 6 yellow, 8 black, 10 brown) |
| `d1 8a`, `d1 8e` | Bold |
| `d4 0a`, `d4 0e` | A line below, 2 is a double one; the second byte is 1 for words only |
| `d4 72`, `d4 76` | Another letter over each |
| `d4 02`, `d4 05`, `d2 01`, `d4 06`, `d4 04` | Lines of another kind, with the same content as the fields above, and back to the usual ones |
| `d4 0b`, `d4 0f` | What comes has its middle, its end or its point at a place; the line is in the middle or at the right |
| `d4 47`, `d8 92`, `d9 88`, `d9 89` | The number of the page, the name or subject of the document, the date, the time |
| `d3 12`, `d3 07` | Something from another file, by its name |
| `d8 6a`, `d8 6e` | Around text that a program made: 1 is that of notes, which is also in units of its own, `f0` what a name stood for |
| `d4 62`, `d4 66`, `d8 97` | Lines that stay on one page; lines that are left free |
| `d8 50`, `d8 51` | Columns: how many (part 2), the gap (3), and how wide each is (5, *probably*); a new column |
| `d9 6a` | A heading, and its level |
| `d9 85` | A note: the number of the unit with its text, and how it is numbered |
| `d9 87` | The number of an item in a list |

## What is read

| In the file | In the document |
|---|---|
| Units | Nothing: their ends are where pages ended once |
| Formats | Sections. A page has a little more room at the right than a line needs. The room that the first page has more than the others is above its first paragraph |
| Headers and footers | The same, with the lines of the format |
| Lines | Paragraphs, see below |
| Lines of another kind | Indents, line spacing and alignment. Lines with letters that are higher than the line may take more |
| Fonts | Courier New for those of which all letters are as wide, Times New Roman for others, and the name of the font if it is known by another. A file does not say how large letters are: 10 to an inch are of 12 points, 12 of 10, and so on; those with widths of their own are of 12 points, or of the size that goes with the width of their space |
| Text at a place of its own | A tab |
| Tabs at a colon | Tabs at a point |
| Letters over others | A line below, a line through, or bold if they are the same. Others come one after another |
| Half a line up or down | Raised and lowered letters |
| The subject and name of the document, dates, names from other files | Fields as Word has them. The value of a name is there if the file has it |
| Numbers of list items | Letters |
| Notes | Footnotes. One with another number than would be its turn, or a sign, has that as its own mark |
| A remark | Hidden text |

**Where a paragraph ends.** After `15` it goes on in the next line, with a space if a word ended there. It does not if the next line is empty, or begins with a space, a tab or a code for lines. In many files there are ends of this kind that somebody typed. One stays in the paragraph as the end of a line if the line has a row of spaces in it, as in a table, or if the next word had room on it with seven letters to spare, or as many more as the file lets lines be shorter. The room is that between the margins, or that of the longest line if there are at least three. Nothing can be said of a line with fields or notes in it, or in a font with widths of its own.

Told as lost: pictures; stops of the printer, counts, conditions, other files, prompts and entries of an index; numbers beside lines; where on the page a line should come; what is printed over letters if it is no hyphen; columns in headers; paper that is made wider since lines go on beyond it.

Not told: how pages were parted, marks for the dictionary, what the program made itself of notes, how notes are parted from the text and how many lines they may have.

A file is taken for this format if it begins with an empty field `e1 03` and goes on with `e2 05`.
