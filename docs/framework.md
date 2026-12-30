# Framework

What a document of Framework is made of, and what this library makes of it. Framework is a program for DOS by Ashton-Tate, from 1984 on, and later by Selections & Functions. It keeps texts, spreadsheets, databases, graphs and programs in frames, and frames in frames: an outline. Documents of Framework II, III and IV and of a later version are read, with names that end in `.fw2`, `.fw3` and `.fw4`. Files of the first Framework were not seen.

No description of the format was found: it was worked out from 599 files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

Numbers have two bytes, the low one first.

| At | What |
|---|---|
| 0 | `03 00` |
| 6 | `ED FB`, and four noughts |
| 12 | The version: 110 to 141 is Framework II, 228 to 255 is III, 318 to 354 is IV, and 611 a later one |
| 18 | How much of the file the blocks take, in steps of 16 bytes. Some files say a bit more than there is |
| 24 | How many blocks there are |
| 0x30 | The blocks |

Versions from 192 on are read as Framework III and later. What is at 2, 4, 16, 20 and 26 is not used.

A block begins at a multiple of 16:

| At | What |
|---|---|
| 0 | How long it is, in steps of 16 bytes |
| 2 | Its number, which is even. Other blocks name it by that |
| 4 | Bits that are not known |
| 5 | What it is |
| 6 | How long its content is: letters, or numbers |
| 8 | From Framework III on: where in the block the content begins |

What follows is two bytes further on from Framework III on, because of the number at 8. The places here are those of Framework III and later; in Framework II they are two less.

| Kind | What it is | Its content | Where that is in Framework II |
|---|---|---|---|
| 00 | A frame with text | Letters and codes | 0x50 |
| 02 | A graph | A drawing | 0x50 |
| 04 | A string: a name, a formula, a program | Letters and codes | 0x0A |
| 06, 15 | How a frame is printed | Pairs of numbers | 0x08 |
| 07 | A cell with text | Letters and codes | 0x12 |
| 08 | A cell with a number | What it shows, with a space behind it | 0x1C |
| 09 | A name with looks, from Framework III on | Letters and codes | |
| 0A, 0C | A frame with frames | Their numbers | 0x50 |
| 0B | The frames in which a database shows its records one by one | Their numbers | 0x50 |
| 0D | A row | The numbers of its cells | 0x0A |
| 0E | A spreadsheet or a database | The numbers of its rows | 0x50 |
| 10 | A program as the computer runs it | | |
| 13 | A library of programs | The numbers of its frames | 0x50 |
| 14 | How wide columns are, from Framework III on. In II it is a string | Letters for each column | 0x0A |

The first block is the frame that all others are in.

| At | In frames and cells |
|---|---|
| 0x0A | What it is in |
| 0x0E | Its formula or program, or 0 |
| 0x10 | In cells, how the number is shown. The two highest bits of the byte at 0x11 say along which edge it is: 0 numbers right and text left, 1 left, 2 in the middle, 3 right |
| 0x1E | The name of a frame |
| 0x20 to 0x3D | Bits, and where a frame is on the screen |
| 0x3E | How a frame is printed, or 0 |
| 0x60 | In a spreadsheet, how wide its columns are. In Framework II this is at 0x0A |

In the list of rows 0 is an empty one. In that of cells an odd number is an empty one that has a format. A spreadsheet is a database if what its columns are said to belong to, at 0x0A in that block, is one of kind 0B. The names of the fields are in its first row then.

## Letters and codes

The letters are those of code page 437, as the screen of a PC shows them, also those below 0x20. Some are something else:

| Code | What |
|---|---|
| `09` | A tab |
| `0C` | The end of a page |
| `0D` | The end of a line, which the program put there instead of a space |
| `FE` | A space at which no line ends |
| `FF` | Room that the program added to make lines as long as others |

Other codes stand between two noughts. The bits 0x40 and 0x80 of the first byte mean nothing more, but for 05.

| Code | What |
|---|---|
| `00 01` left right bits tab `00` | A paragraph begins. Framework II has no tab here, and such a short one can also be in a later file |
| `00 03` n `01 00` | The end of a page that somebody put there |
| `00 04` n `01 00` | Here page n began when it was printed |
| `00 05` bits `00` | How letters look from here on: 0x01 bold, 0x02 italic, 0x04 a line below them, 0x10 superscript, 0x20 subscript, 0x40 a line through them. 0x80 is not known. `85` instead of `05` ends all this, and so does the end of the paragraph |
| `00 08 01 00` | At the end of a few files of 1985. Not known |
| `00 0E` text `00` | Text for the printer or for another program, which does not show |
| `00 0F` bits `00` | A look that is not known |

The code of the first paragraph stands right before the text, and not in it. So a text that begins with this code has an empty paragraph first.

Of a paragraph, left is its first column, from 1 on, with a bit 0x80 that is not known, and right is its last one. If right is 1 or 255 the frame or the paper decides. The tab is how far tab stops are apart. In Framework II that is in the byte at 0x47 of the frame. The bits:

| Bits | What |
|---|---|
| 0x03 | 0 right, 1 left, 2 both, 3 centered |
| 0x7C | How many columns the first line is further in. It is a number of five bits with a sign |
| 0x80 | Not known |

## How a frame is printed

A list of pairs: what, and a number or the number of a string. There are ten letters and six lines to an inch.

| What | |
|---|---|
| 0, 6 | The margin above and below, in lines. Without them it is 6 |
| 2 | The margin on the left, in letters |
| 4 | How long lines are, in letters. Without it that is 65 |
| 8 | How many lines a page has: 66 is letter paper, 70 is A4 |
| 10, 12 | How far the header and the footer are from the edge of the paper, in lines. Without them it is 3 |
| 14, 16, 18 | The header: left, in the middle, right |
| 20, 22, 24 | The footer |
| 40 | Narrow letters, 17 to an inch |
| 52 | The frame begins on a new page |
| 56, 58 | Codes for the printer before and after it |
| 60 | The name of a font or a style of the printer |

38, 42, 44, 46, 48, 50, 54, 62 and 145 were seen too, and are not known. In headers and footers `<page>` is the number of the page, `<date1>` to `<date4>` are the date, `<time1>` is the time, and `<return>` begins a new line. Programs in other languages have other words, such as `<Seite>`.

## What becomes of it

The outline becomes one text. The name of the first frame is the title of the document. The names of the others are headings, as deep as the frame is, and what is in a frame follows its name. Spreadsheets and databases become tables without lines, with what their cells showed when the file was saved. Empty rows and columns at the end are left out.

All letters are Courier New of 12 points, which has ten to an inch, or 7 points if they are narrow. The paper, the header and the footer are those of the first frame that says something about them, and those of frames in it that say something else are told as lost. Where nothing says how long lines are, it is what most of the text says. Lines and columns get one point more than that, for a line that is just full would else become two.

What is told as lost:

- formulas and programs. Of a cell with a formula the result is there;
- graphs, and drawings;
- the frames in which a database shows its records;
- frames that no other one has in its list;
- text for the printer, its codes and its fonts;
- looks and ways of printing that are not known.

How numbers are shown needs no reading, for the file has them as they were shown. Where frames were on the screen, and whether the program numbered them, is not told.

Some schools in Catalonia had a screen font of their own, with capitals with accents where code page 437 has other letters. Nothing in a file says so, and these letters come out as those of the code page: `Æ` is `Í`, for example.

Not tested: the program itself, files with a password, and other code pages. Of 604 files five are not opened. Their bytes above 7F were changed as if all of the file were Russian text that had to go from the code page of DOS to that of Windows, and so numbers in them are wrong.
