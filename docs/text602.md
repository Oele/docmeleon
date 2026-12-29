# Text602

What a document of Text602 is made of, also called T602, the word processor for DOS of Software602 in Prague that most people in Czechoslovakia wrote with around 1990 (`.602`), and what this library makes of it. It reads them and writes none.

We know of no published description. What stands here was worked out from 495 documents of the time. One of them is a page with every look and its name, made to test a printer; another is the manual of a program that says what the commands with a dot do. What is marked with *probably* rests on few of them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is a text in lines. Those that begin with `@` or a dot, two capitals, and a space or the end of the line are commands. The program writes the ones with `@` itself, most of them at the start of the file; the ones with a dot are typed by whoever writes the text.

| Command | What |
|---|---|
| `@CT` | The set of the letters, always the first line of a file: 0 that of the brothers Kamenický, 1 code page 852, 2 KOI-8 for Czech, 3 ISO 8859-2 |
| `@LM`, `@RM` | The columns of the first and the last letter on a line, counted from 1 |
| `@TB` | Where tabs go: a `T` for each stop. Tabs themselves are spaces in the text |
| `@PL` | How many lines a page has, with the margins in it |
| `@MT`, `@MB` | How many of them are free at its top and its bottom |
| `@HM`, `@FM` | How far the header and the footer are from the text (*probably*) |
| `@PO` | How many columns the text is from the edge of the paper |
| `@LH` | Lines to an inch from here on: 6, or 4 and 3 for lines one and a half times and twice as far apart. A line of the last kind counts as two |
| `@HE`, `@FO` | The header and the footer: the rest of the line, with `#` for the number of the page and `0b` between two lines of it. Without a text there is none from here on |
| `@PN` | The number of the page |
| `@OP` | Pages without a number of their own |
| `@PA` | A new page |
| `@CP` | A new page if so many lines have no room on this one (*probably*) |
| `.KP` | The next line is the name of a chapter |
| `.IX` | A word for the index (*probably*) |
| `@ST` | How the screen was (*probably*) |

A line ends with CR LF if somebody ended it, and with `8d 0a` if the program did because the next word had no room. Some files have `8d 0d 0a` for that. `ad` before the end of such a line is a hyphen of the program's. Elsewhere it is a letter, which is § in the first set.
The byte `fe` is a space where no line ends, and `1a` ends the text.

These codes stand between letters. Each starts a look, and ends it where it comes again, on the same line or a later one:

| Code | Look |
|---|---|
| `01` | 12 letters to an inch in place of 10 |
| `02` | Bold |
| `03` | 17 letters to an inch |
| `04` | Italic |
| `0f` | Wide: twice as wide |
| `10` | Tall: twice as high |
| `13` | Underlined |
| `14`, `16` | Raised, lowered |
| `15`, `17`, `18` | What the printer makes of them, such as outlines and shadows |
| `1d` | Big: twice as wide and as high |

Nothing says where a paragraph is indented, or that it is in the middle of the page: there are spaces for that. In many texts the program put more spaces between words, so that lines end below each other.

## What is read

| In the file | In the document |
|---|---|
| Lines | Paragraphs, see below. An empty line is an empty paragraph |
| Spaces at the start of lines | The left indent of a paragraph, and that of its first line. A line in the middle of the page has such an indent too |
| Lines that were filled | A justified paragraph, with one space between words |
| `ad` at the end of a line | A soft hyphen |
| Looks | The same. Letters of 12 and 17 to an inch are of 10 and 7 points, wide ones have room between them, tall ones are a sixth larger and closer together, big ones are twice as large |
| `@LH` | The line spacing. Lines with tall and big letters may take more |
| Pages, header, footer, `#` | The same. A header, a footer or a number that is said later on starts a section with the page on which it stands; one that is said on the first page of a section holds for that |
| `@PA`, `.PA` | A paragraph that starts a new page |
| `@CP` | Lines that stay on one page with the next |
| `.KP` | An outline level: that of the numbers before the name, so 2 for `1.3` |

The font is Courier New of 12 points: all letters of the program are as wide, and that font has those of Czech and Slovak and the lines of tables. A file does not say how large its paper is. It is A4, on which 70 lines go, and longer or wider if the text needs it. The lines of a page are in the middle of that.
Pages have a little less than one line more room than the file says, for lines with large letters.

**Where a paragraph ends.** A line that the program ended goes on in the next one if the first word of that had no room on it, or if it is at least three fifths full, for many texts were changed after that. The lines after the first have to begin below each other. Lines with five spaces or more in the middle, and those that begin or end with a line of a table, are lines of a table and stay by themselves; so does an item of a list.

Lines that somebody ended stay as well, also if they look like a paragraph.

Told as lost: words for the index; looks that only the printer knew; wide and tall letters, which are not quite the same; headers and footers after the last text; what stands behind the end of the text.

Not told: how the screen was.

A file is taken for one of Text602 if it begins with `@CT`, a space and a digit.
