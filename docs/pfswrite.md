# PFS:Write and its family

What the documents of the word processors of Software Publishing for DOS are made of, and what this library makes of them. It reads them and writes none. They are:

- **PFS:Write**, and **IBM Writing Assistant**, which is the same program under IBM's name;
- **Professional Write**, which came after it;
- the word processor of **PFS:First Choice**, whose file has another head and slightly other codes. A database of First Choice is refused.

The names of the files have no ending of their own: many have none, others `.doc` or what the writer liked, and those of First Choice have `.doc`.

We know of no published description. What stands here was worked out from 269 documents of the time, of which 214 are of the first family and 55 of First Choice. One of them was made to show each look of letters with its name. The manual of PFS:Write for the Apple II says what headings, footings and commands do. What is marked with *probably* rests on few files. The sources are in [PROVENANCE.md](../PROVENANCE.md).

These programs show a page as it is printed, and so is the file: lines of letters that are all as wide, with spaces for indents, for tabs and for what stands in the middle.

## The first family

A file has a head of 400 bytes (hexadecimal, as are all places below) and the text after it. Numbers have their low byte first.

| Place | What |
|---|---|
| `000`, `002`, `004` | Lines on a page, and how many of them are free at the top and at the bottom; 66, 6 and 6 in most files |
| `006`, `008` | How many lines the text has, and how many bytes |
| `00a`, `00c` | The columns of the first and the last letter on a line; 10 and 70 in most files |
| `00e`, `010`, `0ac` | How many tab stops there are; what kind each is; their columns. A tab in the text is spaces |
| `149`, `193` | The two lines of the header |
| `1e5`, `22f` | Those of the footer. A line ends with a zero, or with `01` in the older programs, which left there what was in memory if there is none |
| `280` | A length of 6 and a name: `WRD PC` for PFS:Write, `IBM   ` for Writing Assistant, `TYPE 2` to `TYPE 5`. Professional Write is `TYPE 4`, and probably `TYPE 3` too |
| `288` | A length of 4 and a version, `2.00` in nearly all files |
| `35c` | A length and what the writer noted of the document, up to 40 letters |
| `400` | `0c`; the text comes after it, and ends with `0e` |

Each line of the text begins with a byte that says how that same line ends:

| Byte | What |
|---|---|
| `00` | This line was ended by the program, because the next word had no room |
| `01` | This line was ended by the writer |
| `02`, `03` | The same two for lines that are twice as far apart; a line with a space only comes after each (*probably*) |
| `0d` | Any line in PFS:Write, Writing Assistant and `TYPE 2`, which do not say who ended it |

In `TYPE 5` one more byte follows, always `40`.

A letter with a look is two bytes: the letter with its high bit set, and a byte with these bits.

| Bit | What |
|---|---|
| `80` | Always |
| `40` | The high bit belongs to the letter: it is one above `7f` |
| `01`, `02`, `04` | Underlined, bold, italic |
| `08`, `10` | Raised, lowered |

PFS:Write and Writing Assistant have only the first three looks, and letters above `7f` as they are. The letters are those of the PC (code page 437). Some texts that came from Windows or the net were left in the set of those.

`07` begins a code: `07`, the length of the whole, the kind, what it says, the length again, `07`. So the text can be read from both ends, and where something changes there are two codes, the old one and the new one.

| Kind | What |
|---|---|
| `00` | A font by its number in the printer's list; 0 is the usual one. The file does not say what the others are |
| `01` | The ruler from the next line on: the columns of the first and the last letter, how many tabs there are in two bytes, their columns. In `TYPE 5` these are hundredths of an inch in two bytes, the high one first, and the second is the margin at the right (*probably*: there is one such file) |

## First Choice

The head is 200 bytes long, and the text begins after it.

| Place | What |
|---|---|
| `000`, `002` | The columns of the first and the last letter on a line |
| `004`, `006` | How many bytes the text has, and how many lines |
| `008` | A length of 12 and `GERBILDOC`, with a `3` after it from version 3 on. A database has `GERBILDB` |
| `016`, `018`, `01a` | Free lines at the top and the bottom, and lines on a page. More than any paper has: text without pages |
| `01c`, `06e` | The two lines of the header, each with its length before it |
| `0c0`, `112` | Those of the footer |
| `164`, `165` | Where the header and the footer stand: `L`, `C` or `R` |

Up to version 2, `0d` ends a line that the program ended and `0c` one that the writer did. Many files have only the latter.

In version 3 every line ends with `0d` and begins with numbers of six bits to a byte. The bit `80` is always there, and `40` says that another byte follows. In the first of them, `02` is for lines twice as far apart, `04` for a line that shows a ruler and is no text, `08` for a number of three bytes at the end, and `20` for a byte that says how the line stands: `01` if the writer ended it, `02` if it is in the middle.

Looks are written as numbers of that kind behind the letter: `01` underlined, `02` bold, `04` probably italic, `08` for a letter above `7f`, and in the next byte `04` for a raised one.

## Commands

Whoever writes the text can type commands between two stars. `*NEW PAGE*` or `*N*` on a line of its own starts a page, `*JOIN name*` puts another document there and `*GRAPH name*` a picture when the text is printed, and `*PRINTER 27,52*` sends codes to the printer; each may be shortened to its first letter. Other words between stars are names of what comes from a list of addresses. Editions in other languages may have other words for the commands (one French document has `*m 27,73,50*`); those are not known, and stay in the text.

## What is read

| In the file | In the document |
|---|---|
| Lines | Paragraphs, see below. A line with nothing on it is an empty paragraph |
| Spaces at the start of lines | The left indent of a paragraph, and that of its first line. A line that was put in the middle has such an indent too, but in First Choice 3 it is centred |
| Columns, rulers | The margins of the page from the first text, and indents where a ruler differs from that |
| Looks, lines twice as far apart | The same |
| Pages, header, footer | The same. Both are in the middle of their line, as the manual says, and in the middle of the margin. First Choice says where they stand |
| `*1*` in those | The number of the page, from that number on. In PFS:Write and Writing Assistant the last number of the footer is that |
| `*NEW PAGE*` | A paragraph that starts a new page |
| What the writer noted | The title |

The font is Courier New of 12 points, with lines of a sixth of an inch. A file does not say how large its paper is: it is Letter, or as long as the lines of the page if there are more than 66 of them or fewer than 50, and wider if the text needs it.

**Where a paragraph ends.** A line that the program ended goes on in the next one, unless a word of that would have had much room on it. The lines after the first have to begin below each other. If no line of a text was ended by the program, the file does not know: then a line goes on if the first word of the next one had no room on it. Lines with four spaces or more in the middle stay by themselves there, and so do an item of a list and a line without letters.

Told as lost: fonts of the printer; codes that are sent to it; documents and pictures that come in place of a command, which stays in the text; looks and bytes that are not known; text that does not end where the head says.

Not told: tab stops, for no tab is in the text; which printer it was made for.

A file is taken for one of these if it has the name of the program with its length and a version in their places and `0c` before the text, or `GERBILD` with its length.
