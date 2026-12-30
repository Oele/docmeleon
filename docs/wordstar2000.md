# WordStar 2000

What a document of WordStar 2000 is made of, and what this library makes of it. MicroPro sold WordStar 2000 for the IBM PC from 1984 on, beside [WordStar](wordstar.md). It is another program with other files. The library reads them and writes none.

No description of the format was found. All of this was worked out from 37 files, of releases 1, 2 and 3. Some of them came with the program, and one of these says of each of its looks what it is, with that look on it. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

Text in code page 437, with codes in it. A paragraph ends with `0a`, and `09` is a tab. A code stands between bytes `7f`:

- `7f k 7f` is a code by itself;
- `7f k … k 7f` is one that says something, with `k` at both ends.

Here such a `k` is written as its character, or in hexadecimal digits. Numbers are digits with spaces before them, so that they always take as much room. In words that belong together `ff` stands for a space.

Many codes say what held before and then what holds from here on. That way the program can go through a text backwards.

A file begins with `7f 20 "WS2000" ff "1.00"` and the name of the file with the facts about the printer. The version of the program is in the next code, `!`: `Release 3.00`. The format follows, up to the code `v`: what holds for the whole document. Then comes the text, up to `01`. What stands behind that came from the memory of the program, and is no part of the document.

## The format

| Code | What |
|---|---|
| `+`, `*` | Dates |
| `a` | How many lines go on a page: 66, or 62 for laser printers, which leave some free by themselves |
| `^`, `_` | How many are free above and below. Further on in a text that is `z` and `{` |
| `\`, `]` | How many columns of a tenth of an inch are free at the left. Further on `x` and `w` |
| `[` | A ruler |
| `b` | Whether lines are filled up to the right edge |
| `e` | Whether words are parted |
| `g` | Whether pages have a number, if there is no footer |
| `i` | The height of lines, by a number of the printer |

A **ruler** takes 128 bytes: the one before it and the new one, each 64. It has the first and the last column of the lines, counted from 1, and then two bytes for each tab stop: 1, or 2 for one at a decimal point, and the column. The rest is `ff`.

## The text

| Code | What |
|---|---|
| `03` | The end of a line that is not one of a paragraph. The space before it is still there |
| `04`, `05`, `06`, `0a` | Italic, bold, underlined and struck out: the same code begins and ends it |
| `08`, `09` | Lowered and raised, in the same way |
| `08`, no code | The next letter is printed over the last one |
| `10` | A space that binds |
| `1e`, `1f` | A place where a word can be parted, and one where it is |
| `13`, `?` | This line stands in the middle, or at the right |
| `11` | What follows is printed over this line |
| `14`, `(`, `)` | From here on paragraphs are indented by a tab stop, all but their first line are, or only that one is. `17` ends it |
| `1c`, `1d` | Fonts and colors, by numbers of the printer |
| `I` | 255: a new page. 254: a new column. Other numbers: so many lines stay on one page |
| `Z` | How many newspaper columns there were, and how many there are now |
| `H`, `X` | Where the program ended a page or a column |
| `B`, `E`, `F` | A header, a footer and a remark: the same code begins and ends it. At the end it says how many lines it has. The footer that the program makes itself has 999 as its last number |
| `K`, `L`, `M`, `N`, `O`, `P`, `R`, `S`, `T`, `U` | For letters to many: the names of what is in a file with addresses, that file, setting a variable, what is between two in the file, a question, a message, a condition, else, the end of a condition, and the next letter |
| `3`, `4` | A tray of the printer, and a line for the contents |

`&name&` in the text is filled in when it is printed. `&%page&` and `&%date&` are the program's own; in Italian it calls them `%pagina` and `%data`.

## What is read

| In the file | In the document |
|---|---|
| Text and looks | The same |
| Rulers and indents | Indents and tab stops. The ruler of the format is what the page is made for |
| Lines in the middle and at the right | Paragraphs that stand so. A line that is printed over another one goes with it, at tab stops in the middle and at the right. If both begin at the left, the second comes below the first, which is told |
| Lines of a page, and what is free around the text | Paper of letter size with these margins, or a sheet of its own if it has fewer than 58 lines. A ruler that does not fit on it makes it wider |
| Headers and footers | The same. They take their lines from the text, but for the footer of the program, which stands in the margin. One that comes further on is for the next page that somebody begins |
| `g`, and no footer | A footer with the number of the page, as the program prints it |
| New pages and newspaper columns | The same. Columns are all as wide, with half an inch between them |
| `&%page&`, `&%date&`, `&%time&`, `&%filename&` | Fields |
| `&name&`, if the document has that name in one of its codes | A field for letters to many |

**The font** is not in a file, only a number for each that the printer has. Lines are broken for it all the same, and that tells something: if they are as long as the ruler, the letters are Courier of 12 points; if there are up to a quarter more letters, Courier of 10 points; and if there are still more, letters of different widths, for which Times is taken.

Told as lost: other fonts and colors, other heights of lines, the commands for letters to many (all parts of their conditions are in the text), remarks, trays, and lines for the contents.

## On what this rests

37 files: letters and lists that came with the program, forms, a manual page, a form letter, a list for a game, the constitution of the United States, documents of others. All are read, and the words are those that a script of our own finds. One is damaged, and is read as far as it goes. The pages of the longer ones were looked at.

Not tested: WordStar 2000 itself. Not known: the codes `02`, `0e`, `18`, `J` and some of the format, and how files of release 3.5 are made.
