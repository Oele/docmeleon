# 1st Word

What a document of 1st Word and 1st Word Plus is made of, word processors of GST for the Atari ST, the Acorn Archimedes and the PC of 1985 to the early 1990s (`.doc`), and what this library makes of it. It reads them and writes none.

The guide that came with the first version has a page for programmers about its codes. What 1st Word Plus added was worked out from 493 documents of the time. What is marked with *probably* rests on few of them. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A file is its text, line by line as it stood on the screen. Lines end with CR and LF, and on the Acorn with LF alone. A line that begins with the byte `1f` is no text but says how something is, and the byte after it says what. It may also stand right behind a text, without an end of the line before it.

| Line | What |
|---|---|
| `1f 0` | The pages, always the first line of a file: digits, see below |
| `1f 1`, `1f 2` | Header and footer: what stands at the left, in the middle and at the right, with `1f` between them. `#` is the number of the page. Later versions have one more `1f` and a digit |
| `1f 9` | A ruler, which holds up to the next one: `[`, a dot for each place, `7f` or `07` for a tab stop, `]`, and in 1st Word Plus three or four digits: how wide letters are (0 to 3: 10, 12, 17 and 5 to the inch), whether lines are filled, lines for each line of text, and one that is not known |
| `1f 6` | A ruler in older letters: `L`, dots, `T` for a tab stop, `R` |
| `1f F` | How footnotes stand on a page: 7 or 10 digits, not known |
| `1f R` | The ruler of footnotes |
| `1f N`, `1f E` | The text of a footnote starts, with its number, a colon and 12 digits about where it is; and it ends. It stands near its mark, in the middle of a paragraph if need be |
| `1f 8` | A picture: 9 digits and the name of a file. Empty lines after it keep its room |

The pages are five numbers of two digits, in lines of a sixth of an inch: how high the paper is, from its top to the header, from there to the text, from the text to the end of the footer, and from there to the end of the paper. Then come two digits for the width in 1st Word, three others in 1st Word Plus.
Later versions of that have 32 digits: the same five are in them once more, with three digits each, in half lines.

In a text, bytes below 20 are codes:

| Code | What |
|---|---|
| `0b` n | This line and those after it stay on one page: n − 10 lines (hexadecimal), or 100 − n if n is 80 or more. In that case the page ended here |
| `0c` | A new page, at the start of a line |
| `18` | On both sides of the mark of a footnote: how many lines it takes, a comma, its number |
| `19` | A hyphen of the program's, at the end of a line in a word |
| `1b` n | How letters look from here on: 80 and 1 bold, 2 light, 4 italic, 8 underlined, 10 raised, 20 lowered |
| `1c` | Makes the space before it one wider |
| `1d` | An indent. With the `1c` after it, it goes up to a tab stop |
| `1e` | A space between words |
| `20` | A space that is always as wide as a letter, and where no line ends |

Nothing else marks a paragraph: it ends where a line ends without a space `1e`. Its lines after the first are set below each other with indents.

## What is read

| In the file | In the document |
|---|---|
| Lines | Paragraphs, see below. An empty line is an empty paragraph |
| Indents at the start of lines | The left indent of a paragraph, and that of its first line |
| Indents elsewhere | Tabs. If one did not go to a stop of its ruler, the paragraph has stops of its own |
| One indent that puts a line in the middle or at the right edge | A centred paragraph, or one at the right |
| Lines filled with `1c` | A justified paragraph |
| Spaces of the kind `20` | No-break spaces in paragraphs of more than one line, and plain ones elsewhere |
| Hyphens `19` | Soft hyphens |
| A line of `1d 1c` below each line | Double line spacing |
| Looks | Bold, italic, underlined, raised, lowered; light letters are grey |
| Letters | Those of the Atari ST, with the arrows and other signs that it shows for codes below 20. In files with LF alone those of RISC OS |
| Rulers | How wide the text is, as the page's margins and the right indent; tab stops; the size of letters |
| Pages, header, footer | The same. Header and footer have a tab stop in the middle and at the right |
| `0b` | Lines that stay together, and with the next |
| Footnotes | Footnotes, with numbers from 1 |

The font is Courier, of 12, 10 and 7 points for 10, 12 and 17 letters to an inch, and of 12 points with room between the letters for 5. All lines are 12 points high, as in the program. A file does not say how wide its paper is: it is 8.5 inches, that of A4 if it is 70 lines high, and wider
if a ruler needs it. The text is in the middle of it, since the left margin was chosen when printing. Lines that are longer than their ruler says keep their length, as far as the page goes.

**Where a paragraph ends.** A line that ends with a space goes on in the next one if the first word of that had no room on it, give or take three letters, or if the lines were filled. Otherwise somebody typed a space at the end of a line. A line that ends with a hyphen goes on as well, unless there
are long lines around it that do not. The hyphen stays: nobody can tell one that belongs to the word from one that somebody typed to part it.

Many texts have lines that end without a space, because they were written elsewhere and only opened here. These stay lines, as they do in the program.

Told as lost: pictures, which are files of their own; codes that were typed for a printer; a mark without the text of its footnote, whose number stays. The text of a footnote without a mark gets one where it stands.

Not told: what stands on this page as not known, and the zeros behind some files.

A file is taken for one of 1st Word if it begins with `1f 0`, 10 to 64 digits, and the end of a line. Without its "WP mode" the program saves plain text, which is not known from any other.
