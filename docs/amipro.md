# Ami Pro

What a document of Lotus Ami Pro is made of, a word processor for Windows of 1990 to 1994 (`.sam`), and what this library makes of it. Word Pro, which came after it (`.lwp`), has files of another kind: they begin with `WordPro`. They are known by that and not read.

No open description of the format was found. What follows was worked out from 920 different documents of the time, by comparing them with each other, and from Lotus' help for the macro language of Ami Pro 3.0, which says what the program can do and in which words.
Some of the documents are test sheets for printers, in which each look of letters is named in that look. What is marked with *probably* was seen in few files or follows only from the order of a list. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is text, in lines that end with CR and LF, or with one of the two where another system has had it. All lengths are in twips, 20 to a point, unless something else is said.

Before the text there are sections. A section is a line with its name between brackets, and what it says stands on the lines after it, one tab further in than its name. Sections stand within others in the same way, and after them the outer one can have more lines.
The text begins after `[edoc]`. It ends with a `>` at the start of a line, or with the file. After it come the bytes of pictures, and `[Embedded]` with a list of them.

| Section | What |
|---|---|
| `[ver]` | The version: 4 in all files but two, whatever version of Ami Pro they are of, and 3 in those, one of which is of 1989. All files begin with it, and so do style sheets and macros |
| `[sty]` | The name of the style sheet |
| `[charset]` | 82, and the name of the set of characters: `ANSI (Windows, IBM CP 1252)`, others with `1250`, `CHINESEBIG5`, `CHINESEGB2312`, `SHIFTJIS` |
| `[lang]` | The language, see below |
| `[desc]` | What the document says of itself, see below |
| `[fopts]` | Notes, see below |
| `[tag]` | A style, for each |
| `[frm]` | A frame, for each |
| `[lay]` | A layout of pages, for each. `[elay]` comes after the last |
| `[pg]` | Which paragraphs are on which page |
| `[prn]`, `[port]`, `[files]`, `[revisions]`, `[lnopts]`, `[docopts]`, `[GramStyle]`, `[l1]` | Printer, port, linked files, revisions, numbers of lines, options, checking of grammar. Not read |

**Almost half of the files have no styles and no layouts**: somebody chose to leave them in the style sheet, which is a file by itself. Then only the names of the styles are there. Each is told as a lost style, and the page as lost too.

`[lang]` counts from 1: American, British, French, Canadian French, Italian, Spanish, German, Dutch, Norwegian, Swedish, Danish, Portuguese, Finnish, medical American, Swiss German, Greek, Brazilian, Australian, Polish, Russian, Catalan, Nynorsk, and Dutch in its other spelling.

`[desc]` has a description on its first line, fields with a meaning of one's own on the lines 1 to 4 and 15 to 18 (counted from 0), dates in seconds from 1970 on 5 and 7, the number of revisions on 6, counts on 8 to 13 and keywords on 14.

`[fopts]` has bits (1 notes at the end of the document, 2 numbers begin again on each page, 4 a line of one's own above them), the first number, and the length and the place of that line.

## The text

An empty line ends a paragraph, and a paragraph without anything is an empty line by itself. Other ends of lines mean nothing: the program breaks lines at about 80 letters.

A paragraph can begin with the name of its style between two `@`. Without it, it has the style "Body Text", or in documents of other languages that of the second function key. If its text begins with `@`, there are two of them.

What is no plain letter stands between `<` and `>`:

| In the file | What |
|---|---|
| `<<` `<;>` `>>` `<[>` | `<`, `>`, `>` and `[` |
| `</x>` `<\x>` | The letter with 0x40 or 0x80 more than x |
| `<*x>` | The code with 0x20 less than x: a sign, or 0x0A for the start of a new line. The code can also stand there by itself |
| `<+x>` `<-x>` | A look begins or ends. Its number is 0x20 less than x |
| `<:…>` | A mark, by the letter after the colon |
| `<:F`, `<:H`, `<:h`, `<:N` and the end of a line | A mark with a text of its own, which is written as the main text is, up to a `>` at the start of a line |

A `<` that begins nothing of this is a letter. A `>` in the midst of a line is one too. In sets of characters with letters of two bytes the second byte can look like one of these signs; and a letter that is written with `</x>` or `<\x>` is one of the western set there.

### Looks

| Number | What | In a document |
|---|---|---|
| 1, 2, 3 | Bold, italic, underlined | the same |
| 4 | Only words are underlined | the same |
| 5 | Struck through | the same |
| 6, 7 | Above and below the line | the same |
| 8 | Small capitals | the same |
| 9 | Two lines below | the same |
| 10 | *Probably* protected: nobody may change it | told as lost |
| 11 | Capitals | the same |
| 12, 13 | Small letters; a capital for each word | the letters are changed, and it is told |
| 14 | No hyphens here | told as lost |
| 32 to 35 | The paragraph stands at the left, at the right, in the middle, at both sides | the same |
| 15, 48, 49 | Not known | told as lost |

### Marks

| Mark | What |
|---|---|
| `f` size, family and font, red, green, blue | The font changes, up to `<:f>`. What is empty stays as it was. Before the name stands one letter, 0x20 more than the number that Windows has for the family |
| `S+` n | The room from line to line: −1 single, −2 one and a half, −3 double, or n twips |
| `I` all, first, rest, right | The edges of this paragraph |
| `R1,` count, kind, place… | The tab stops of this paragraph. `R` without anything: those of its style |
| `p` options, name | After this paragraph comes a new page. If the options have 0x80, it has the layout of this name |
| `c` | After this paragraph comes a new column |
| `t` n, `A` n | A table or another frame hangs here: the n-th from 0 of the frames that hang in a text |
| `P` kind, page, number, words | The number of the page: 1, I, i, A or a. It is shown from this page on, which has this number. `0,0` or `9999,0`: from the first page on, as it is. The words stand before it |
| `H` and `h`, options | A header or a footer from this page on: 1 header, 2 footer, 4 left pages, 8 right pages. One without words ends the one before it, and of two on a page the last one holds. That it holds for the page on which it stands follows from where these marks are: most of them in the first paragraph of a page |
| `F` | A note |
| `N` | A remark. Told as lost |
| `Z` name, `Z~` name | A bookmark begins and ends |
| `X` kind, number `;` command | A field: a command of the macro language, and what it showed, up to `X~`. The kinds 4 (a number in a sequence, which is in the lowest 15 bits of the number), 8 (an entry of an index) and 11 (one of a table of contents) have no end |
| `M` name, `e` a, b, name | A field that is filled in from a list, and what it showed, up to `M` or `e` without anything |
| `D`, `r`, `k` and a letter | Today's date, that of the last change and that of the first day, in the way of this letter |
| `d`, a letter and two bytes | Something that the document says of itself: 1 its name, 2 its name with its folder, 3 its style sheet, 4 and 5 dates, 6 the number of revisions, 7 its description, 8 to 15 the fields with a meaning of one's own |
| `B` sign | A sign of the list below |
| `O+` letter, `O-` | Each letter is struck with this one. Comes as struck through |
| `V`, `v` | Revisions. Told as lost |
| `s`, `#` height, width | Nothing that can be seen: how high and wide the paragraph was on the screen |
| `U`, `G`, `W`, `b` | Not known. Told as lost |

Fields come as those of other word processors where they have the same: the number of pages, words, letters and revisions, sequences, entries of an index and a table of contents, dates, and names for form letters. Of all others stays what they showed.

### Signs

`<*0>` and the nine after it (codes 0x10 to 0x19) are • ● ▪ ■ □ ♦ ◆ ◦ ○ ✓. The codes 0x07, 0x08 and 0x0B to 0x0F are *probably* the seven that follow them in the program's list: 📌 ❏ ❐ ☐ ☒ ➣ ➢.

In what stands before the paragraphs of a style, the codes 0x1A to 0x1E are a number as 1, I, i, A and a, and 0x1F is one star, two stars and so on.

## Styles

The lines of a `[tag]` are its name and its function key; then come its sections, and then the name of the style of the next paragraph, the number of tab stops, for each a kind and a place, and a number that is not known.

| Section | Lines |
|---|---|
| `[fnt]` | Font, size, colour (red in the lowest byte), looks |
| `[algn]` | Options, unit, the left edge of all lines, how much further in the first line is, and the others |
| `[spc]` | Options, room from line to line, its unit, room above and below, its unit, how close letters stand, in hundredths |
| `[brk]` | Options |
| `[line]` | Options, length, unit, colour, not known, the line above and that below, the room at each, unit |
| `[spec]` | A sign, the level, what stands before the paragraph, its room, the unit, whether a space comes after it in place of a tab, its looks, when its numbers begin again |
| `[nfmt]` | How numbers look in tables. Not read |

- Looks: 1 bold, 2 italic, 4 underlined, 8 words underlined, 16 *probably* capitals, 64 *probably* two lines below, 256 above the line. 2048 is not known. The bits 0x4000 and 0x8000 say what kind of font it is.
- Options of `[algn]`: 1 left, 2 right, 4 in the middle, 8 at both sides, 16 the right edge is as far in as the left one, 256 hyphens.
- Options of `[spc]`: 1 single, 2 one and a half, 4 double, 8 as on the next line.
- Options of `[brk]`: 1 a page before, 2 one after, 4 may be parted, 8 stays with what is before it, 16 with what is after it, 128 a column before, 256 one after.
- Options of `[line]`: 1 above, 2 below, 4 as long as the text, 8 from edge to edge, 16 of a length of its own.
- Lines: 1 is a hairline, 2 to 7 are 1 to 6 points, 8 and 9 two lines of 1 and 2 points, 10 to 12 a thin and a thick one.
- Tab stops: 1 left, 2 middle, 3 right, 4 at the point; with 0x4000 hyphens before them, with 0x8000 dots, with both a line.
- Numbers begin again: 2 after a paragraph of a lesser level, 4 after one of any other style; 8: the numbers of the levels above stand before its own; 16: it stands at the right of its room.
- What stands before a paragraph begins at the left edge of all lines, and the text where the first line does.

In version 3 the first line of `[spec]` is the number of a sign, from 1 on.

## Pages

A `[lay]` has a name and options: 0x200 one layout for all pages, 0x400 left pages are as right ones the other way round, 0x800 the header begins on the second page, 0x1000 the footer does. Its sections are `[rght]` for the right pages, `[lft]` for the left ones, and then `[hrght]`,
`[frght]`, `[hlft]` and `[flft]` for the headers and footers of both. What a header has does not stand in it but after it: `[lyfrm]` with its frame, `[frmlay]`, and `[txt]` with its text.

The lines of `[rght]`, `[lft]` and `[frmlay]`:

| Line | What |
|---|---|
| 0, 1 | Height and width |
| 3, 4, 6, 7 | The margins at the left, the top, the bottom and the right. In the `[frmlay]` of a header the fourth is how far it is from the edge of the paper, and in that of a footer too |
| 8 | Options: 1 columns end at the same height, 2 a line between them, 4 lines around |
| 9 to 13 | How those lines are |
| 14 | The number of columns; then for each its left and its right edge, the number of its tab stops, and for each of those its kind and its place |

`[pg]` has the number of pages, and for each a line: the number of its last paragraph, counted from 1, another that is not 0 if that paragraph goes on on the next page, seven more, and the name of its layout up to a tab. This says which layout the first page has; what comes after a mark for a page has the one named there.

## Frames

The lines of a `[frm]` are its page, options, the left edge, the top, the right edge and the bottom on the page, the sides that have a line, how that is, its thickness, its shadow, its colour, the colour behind, and its number. The options are 0x100 on all pages, 0x2000 and 0x400000 on odd and on even ones, 0x80000
it hangs in the text. In it are `[frmlay]`, and `[txt]`, `[isd]` or `[tbl]`. A frame with none of these is a line or a box.

Marks in the text count the frames that hang in it. Cells of tables count the others.

A document of this library has no place on the page for what stands beside its text. A frame that hangs in the text comes after its paragraph. One that does not comes before the text of its page if its middle is in the upper half, and after it otherwise. That is told, and so is a frame that is on more than one page; lines and boxes are lost.

### Pictures

An `[isd]` names its picture on the first line, as `.X` and a number. Line 7 is how wide it is shown, line 8 what its height is less than 65536, line 10 how far it is turned. Where the first two are 0 it is as large as its frame. The frame shows no more of it than there is room for: what is cut off is cut off here too.

The last line of a file says at which byte `[Embedded]` is. After it comes a line for each picture: its number, the end of the name that it would have as a file, and two places, each with a length. The first is its file: a bitmap or a metafile of Windows, TIFF, an object of another program, a drawing of Ami Pro itself (`SM`), or something for a
printer. Where it is only linked, there is none. The second is how it looked on the screen:

| Place | What |
|---|---|
| 0 | `SS` |
| 2, 4, 6 | Width, height, and bytes to a row, two bytes each |
| 8, 9 | Bits to a dot, and planes |
| 10, 12 | Dots to an inch, across and down |
| 18 | The rows, as Windows has them for a screen |

A picture whose file is of a kind that no document has comes as it looked on the screen, which is told.

### Tables

The first line of a `[tbl]` is the number of rows and of columns, the height of a row and the room below it, the width of a column and the room beside it, and options: 1 rows are as high as their text, 4 the table stands in the middle. `[h]` and `[w]` have a line for each row and column that is otherwise: its number from 0, its size and its room.

`[data]` has a line for each cell in which there is something, after it its text if it has one, and after that its formula if it has one:

| Number | What |
|---|---|
| 0, 1 | Row and column, from 0 |
| 2 | 64 it has a formula, 128 it is one with others, 256 it is the first of those, 512 there is a colour behind it |
| 3, 4 | How many rows and columns the first one takes |
| 5 | The shade: 11 for a colour of one's own |
| 6 | Its lines, four bits for each side from the lowest: left, right, top, bottom. The numbers are those of `[line]` |
| 7 | It has a text |
| 9 | The colour behind it |
| 10, 11 | 1 if a frame stands in it, and which one |

## What the library does not do

It does not write the format. It does not read the style sheet that a file names; where the styles are only there, they are told as lost. Formulas in tables come as what they showed. Revisions, remarks and Ami Pro's own drawings are not read.
