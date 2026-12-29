# SimpleText and TeachText

What a text of SimpleText is made of, and of TeachText before it: the small programs with which every Macintosh until Mac OS X showed its "Read Me" files. This library reads them and writes none. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

The text is in the data fork, and nothing else is: letters of the Macintosh, lines that end with CR, and tabs. What it looks like is in the resource fork. The type of the file is `TEXT`, or `ttro` for one that can only be read; its creator is `ttxt`.

| Resource | What |
|---|---|
| `styl` 128 | The looks: how many there are, in two bytes, and 20 bytes for each |
| `PICT` 1000, 1001, … | The pictures, up to the first number that is not there |
| `snd ` 10000 | A sound that belongs to the text, by what Apple says; no file with one was found |

A look has, with the highest byte first: the letter where it begins (four bytes), the height of its lines, how much of that is above the foot of the letters, the number of its font (two bytes each), its face and a byte that is not used, the size (two bytes, 0 for 12), and red, green and blue (two bytes each). The face has a bit for bold (1), italic (2), underlined (4), outline (8), shadow (10, hexadecimal), letters closer together (20) and further apart (40).

A picture has no place of its own: the first hard space (CA) in the text is where the first one is, the second hard space is for the second, and so on. The program shows it in the middle of the window, over what stands there. Whoever made such a file put empty lines after the hard space to make room.

There is nothing else: no margins, no alignment, no pages. Many other programs save a text with a `styl` in the same way.

Without the resource fork such a file is a text like any other. So this format is only seen in MacBinary, AppleSingle or BinHex, which keep both forks.

## Which files these are

`kind` looks at the type that the wrapper says. A `ttro` is surely of this format. A `TEXT` may be, as any program could save its texts so: if the bytes of the data fork are surely of a format, such as RTF, it is that. Files of the type `TEXT` that are no text at all are refused; that shows in the first hundred bytes.

## What is read

| In the file | In the document |
|---|---|
| Lines | Paragraphs. LF, and CR with LF, end a line too |
| Faces, sizes, colours | The same. The font and size that most of the text has are those of the document |
| Fonts | By the number that Apple gave them. One with a number that no font has on every Macintosh is Geneva, as in the program, and that is told |
| Tabs | Tabs, at the usual stops of the program that shows the document |
| Pictures | In a paragraph of their own, in the middle. Text of the same line comes before it. The empty lines that make room for it are left out, and no more of them than its height asks for |
| Hard spaces after the last picture | Hard spaces |
| Sounds | Lost, and told |

Letters are those of Mac OS Roman, as it was before the euro. Fonts of Japan, China and Korea have numbers from 4000 (hexadecimal) on, and their text is read in the sets of those scripts. Other scripts give the letters of ASCII only, and that is told.

**Text without a font of its own, on a Japanese Macintosh.** The fonts 0 and 1 were others there, and many files have no looks at all. If the bytes above ASCII make pairs of Shift JIS and enough of these are kana, such text is read as Japanese.

## How it was tested

Of 715 files of others with one of the two types, 688 were read; the other 27 are no texts. 539 have looks, 76 pictures. A separate script made the text of the same bytes: the lines are the same in 641 of them; in the others the script did not know a letter, or signs of the font Chicago. The first pages of 20 were looked at, most of them with pictures. SimpleText itself was not used.
