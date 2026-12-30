# ST Writer

What a document of ST Writer is made of (`.stw`, `.txt`, `.doc` and others), and what this library makes of it. ST Writer is the word processor that Atari gave away with the ST, made after AtariWriter for its machines of 8 bits. Later editions are ST Writer Elite and MagniWriter ST. Documents of versions from 1986 to the nineties were seen: they are all the same.

The program's manuals say what its commands do, but not how a file has them. That was worked out from 119 files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

| At | What |
|---|---|
| 0 | `Do Run Run STWRITER.PRG`, 00: what to do if somebody opens the file on the desktop |
| 24 | Tab stops: 80 bits, one for each column of the screen, the high bit first |
| 34 | The text, up to the end of the file |

By its first bytes a file is known for sure. The program saves plain text with them too, so that there are listings and sources of programs among these files.

A line ends where somebody typed Return, with 00; the program breaks it where it has to when it prints. A tab is typed as blanks. The letters are those of the Atari ST; 7F shows as a small house, which the manuals call a delta. All other bytes below 0x20 are commands:

| Byte | What |
|---|---|
| 01 | A number for a heading of the level 1 to 9, such as 2.1; 0 begins again |
| 02, 14, 19 | The bottom margin, the top margin and the height of the paper |
| 03 | The line is in the middle; twice, it is at the right |
| 04 | From one paragraph to the next |
| 05 | A new page, or column; with a number only if there is no room for so many lines |
| 06, 08 | The line is a footer or a header. There may be two of each |
| 07 | How letters look: the sum of 1 for bold, 2 for condensed, 4 for italic and 8 for elite |
| 09 | The indent of the first line of a paragraph; less than 0, that of the others |
| 0A | 1 fills the lines up to the right margin |
| 0B | The rest of the line is a remark |
| 0C, 12 | Where lines begin and end |
| 0D, 0E | The same for a second column |
| 0F | The number of a character for the printer |
| 10 | A paragraph begins |
| 11 | The number of the page; if it is less than 0, right and left change places in the headers of every other page |
| 13 | From line to line |
| 15 | An end of a block that was marked |
| 16 | The rest of the line is the name of a file to be printed after this one |
| 17 | The printer waits for paper after each page |
| 18 | Characters for the printer, up to the next 18 |
| 1B, 1C | Half a line up or down |
| 1D, 1E | Underlined or not; letters twice as wide or not |
| 1F | A blank that is filled in when a form letter is printed |

A number is typed out behind its command, and a blank behind that belongs to it. Behind the number of 07 any letter does: old editions put a blank there and later ones a hyphen. Behind 01 comes one digit and then the text.

Lengths down the page are in half lines, 12 to the inch, and those along a line in letters from the left edge of the paper: 10 to the inch, 12 in elite, 17 condensed and 20 in both. A new document has `02` 12, `04` 4, `07` 0, `09` 5, `0A` 0, `0C` 10, `12` 70, `13` 2, `14` 12 and `19` 132 on its first line, which is not printed.

`@` in a header or footer is the number of the page.

### How the program prints

This was found with a reference manual that has a table of contents with the pages of 55 topics: only so do all of them come out on their pages.

- A line has room for as many letters as there are from its beginning to its end. If lines are filled it has room for one more: in four bulletins the lines that somebody drew are that much longer where this is on, and not where it is off.
- A page has one line more than its margins leave room for.
- `04` counts from line to line, so that the room above a paragraph is that less `13`.
- A line with only commands is printed as a line without text, except the first of the file, those of headers and footers, and remarks. A line with only 05 is none either: headers that stand behind it are for the page that it begins.
- A header that stands behind the first text of a page is for the next one. What it says of its margins and letters is not for the text.
- Looks go on over the ends of lines.

## What becomes of it

Each line up to a Return is a paragraph, also one without text. Letters are Courier of the size that is as wide: 12, 10, 7 or 6 points. Lines are as high as the file says. One line of a paragraph may be alone on a page, as it was.

The page has the margins of most of the text, and paragraphs with others are indented. The paper is 8.5 inches wide, or as A4 if it is as high; the file does not say this. It is wider only if text needs it. Text without margins, of which no line is wider than the screen, was ended by hand: then the longest line gives the margins.

Two columns become a section with two columns. They begin where the file says it and end with the page, as in the program. A new page within them is a new column. A condition for a new page becomes paragraphs that stay together.

If a header or footer changes on the first page, that page has its own. If it changes on a later one, a new section begins there on the same page. The first page with a number is number 1 if the file does not say another: so says the manual. Headers that change places become those of odd and even pages.

Numbers of headings become a list with levels. A blank of a form becomes a merge field with a name of ours, `Entry1` and so on. A last page without text is left out.

## Told as lost

- Remarks, the file to be printed next, and what is sent to the printer as it is.
- Letters twice as wide become letters with as much room between them, as the program shows them on the screen.
- Margins of the page that change in the middle of one: they count from the next section on.
- A footer set or cleared after the last paragraph of a page applies to that page. If the text since the last explicit page break has already flowed onto another page, the final change is reported as lost so that earlier pages keep their footer.
- Commands in places where they do nothing we know of, such as 03 or 08 behind text, or without their number.
- A number for a heading in the middle of a line stays as text.
- A file whose margins above and below are 0 was not for pages. It gets margins of an inch.
- Sectors of noughts at the end of a file: they were not copied from the disk.

Not told: tab stops, which are only for typing; the waiting for paper; and marks of blocks.

Not seen in a document that is whole: 0F, 11 with a number above 0, 18, and 1F but once. What they do is as the manuals say. Not known are what the program does with a half line that is not taken back at the end of a line (here it ends there) and with a command that stands in an odd place. Not tested: ST Writer itself. Files of AtariWriter were not among these; the program gets them over a cable, and they are not read.
