# ChiWriter

What a document of ChiWriter is made of, and what this library makes of it. ChiWriter is a word processor of Horstmann Software Design for DOS, from 1986 to the middle of the 1990s, for texts with formulas (`.chi`). All its letters are as wide as a column, and a formula is made of signs that stand above each other.

No description of the format was found: it was worked out from 77 documents, 36 of versions 1 to 3 and 41 of version 4. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## Versions 1 to 3

A file has lines of text with codes. The first line is `\1cw`, and in later versions the version behind it. After the last line is a byte 1A.

Then come the fonts, `\U` with the key of the font and its name, and numbers, `\p` with two letters and the number:

| Letters | What |
|---|---|
| `PL` | How long the page is, in half lines, of which there are 12 to the inch |
| `TM`, `BM` | How many half lines are free at the top and at the bottom |
| `LM` | How many columns are free at the left. There are 10 to the inch |
| `RM` | The last column of the text, counted from 0 |
| `PS` | The number of the first page |

A file without fonts has the usual ones, in this order: STANDARD, SMALL, ITALIC, BOLD, COMPUTER, SYMBOL, GREEK, LINEDRAW, MATHI, MATHII, UNDERLIN, ORATOR, SCRIPT, GOTHIC.

The parts of a document each end with a line `\=`. The text itself has no line before it. The others have: `\HD`, `\HE`, `\H1` to `\H3` for the headers of all pages, of even pages, and of the first three, `\F…` for the footers, `\S` for the line above footnotes, and `\N` and a letter for the footnote with that letter.

A line that begins with `\+` stands half a line above the one after it, and one with `\-` half a line below the one before it. There may be several of each. The columns of all these lines are the same.

| Code | What |
|---|---|
| `\1` to `\9`, `\0`, `\!`, `\"`, `\#`, `\$`, `\%`, `\&`, `\'`, `\(`, `\)`, `\*` | The font from here on, the first to the twentieth. In version 2 those from the eleventh on are `\a`, `\b` and so on |
| `\` and a blank, `\.`, `\-`, `\=` | A column that the program made: to fill the line, before a tab stop, or beside text in the middle. The last three show as that sign |
| `\[` | The last column of the room before a tab stop. Text starts behind it |
| `\]` and a sign | The text before it ended at a tab stop, or has this sign there |
| `\^` | Text in the middle, before and after the room beside it. If it is only before it, the text stands at the right |
| `\,` | The end of a paragraph |
| `\/` | The end of a page |
| `\A` | The hyphen before it is one of the program's |
| `\B` | The hyphen before it is one of the writer's |
| `\@` | The number of the page |
| `\F` and a letter | The footnote with that letter |
| `\_` | The line runs from right to left |
| `\\` | The sign itself |

Letters above 7F are those of code page 437. The Czech versions, which say `Verze` in the first line, have those of the Kamenický brothers.

## Version 4

A file is made of lists in round brackets, each with a name. After the last one is a byte 1A.

| List | What |
|---|---|
| `CHIWRITER` | The version |
| `FONT` | Numbers of fonts, each with its name |
| `DOC` | `DPI` and `DPC`: dots to the inch, and to a column. `PWID`, `PLEN`: the paper. `TOP`, `BOT`, `LFT`, `RGT`: the margins. `FNSTART`, `PGSTART`: the first numbers of footnotes and pages. `CODEPAGE`. `USER`: whose program it was |
| `STYLESHEET` | Lists `STYLE` with `NAME`, `LNAME` (a longer name) and `PAR` |
| `HEADER`, `FOOTER` | `D`, `E`, `1`, `2` or `3` as in the older versions, and a `BLOCK` |
| `MAIN` | The text, a `BLOCK` |

A `BLOCK` has paragraphs, `PAR`. Of these the first list with text in it is `T`, and the others say how it stands: `STYLE`, `LFT`, `RGT` and `INDENT` (with `in` for inches, `col` for columns and `ln` for lines), `ABOVE` and `BELOW`, `SPACE` (3 is one line, and each more is a quarter), and `ALIGN`: `L`, `R`, `C`, `F` for filled lines, `D` for a drawing and `T` for a table.

In a text, lines of the file end as blanks do, but not behind the end of one of the text. `\(`, `\)` and `\\` are the signs themselves. A text begins with font 1. In it are:

| Code | What |
|---|---|
| `(F n)` | The font from here on. In font 0 `h` is the number of the page and `x` that of the footnote |
| `(S n)` | The next sign stands so many quarters of a line above the column before it, or below it. For a superscript there is a blank before it |
| `(E L)`, `(E S)`, `(E I)`, `(E H)` | The end of a line, of a page, and of a page where the writer ended it |
| `\h(S 0)` | A word may be parted here |
| `\H` | A word is parted here |
| `(N …)` | A footnote, a `BLOCK` |
| `(I …)` | Words for the index, a `BLOCK` |
| `(BOX …)` | Things in rows and columns |

A box has `DIM` with the numbers of rows and columns, `BINFO` with its `NAME`, `CINFO` (how wide each column is, the room behind it, and `L`, `C` or `R`) and rubber bands, and then the text of all cells, row by row. A cell with `\c` belongs to a rubber band. `(MCELL C 3)` at the start of a cell says that it takes three columns. A rubber band `RB` has a `NAME`, a `POSITION` (`H` and a row, or `V` and a column) and an `EXTENT`, its first and last cell. The bands make the box a fraction, a root, an integral, a matrix in brackets or a table with lines.

## Fonts

A font is a name and a drawing for each key; the letters of STANDARD are those of the keys. Which signs GREEK, SYMBOL, MATHI, MATHII, LINEDRAW, FOREIGN, RUSSIAN and CHEM1 have was seen in the fonts that came with the program, and in the table by which the makers' own converter turns them into TeX. People in Russia made fonts in which the letters stand as on their keys (RUSS, NORM__R and others); for those the library knows the Russian keys.

A few signs were made in two halves above each other, as large brackets, integrals and the lines at the side of a frame. If both are there, they become one sign.

## What becomes of it

All letters become Courier New, as large as the columns ask for. SMALL is three quarters of that.

- **Text.** Lines that the program filled become a paragraph again, and its own hyphens go. A line that ends though the next word had room on it stays one. Room before a tab stop becomes a tab.
- **Superscripts and subscripts** are signs above or below a blank. Signs that are meant for it become the accent of the letter they stand on.
- **Formulas in lines** of which more stands above each other: each half line that has something in it becomes a line, with the signs below each other as they were. Nothing is lost, but it takes more room. It is told as not exactly the same.
- **Boxes with formulas** become text on one line, as `(-b±√(b^2-4ac))/(2a)`. This is told as well.
- **Boxes with tables**, and lines with columns in paragraphs for tables, become tables with their lines.

Told as lost: headers and footers of only the second or the third page, words for the index, pictures (they are in files of their own), fonts that are not known (their letters stay as they are typed) and keys without a sign.

Not tested: the program itself.
