# Windows Write

What this library makes of the documents of Write, the word processor that came with Windows from 1.0 to 3.11, and where it had to choose. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A `.wri` is a row of pages of 128 bytes. The first says where the rest is: the text, how its characters look, how its paragraphs stand, the paper, where the printed pages began, and the names of the fonts. Files start with
`31 BE`, or with `32 BE` if there are objects of other programs in them, which only the Write of Windows 3.1 knows.

Word for DOS has files with the same start and other contents. They say 0 where Write says how many pages the file has; `is_write` looks at that, and refuses them.

`File::parse` keeps every byte, and `to_bytes` gives the same file. `File::parts` takes it apart, and `File::from_parts` makes a file of parts. The list of printed pages is not among them: Write makes it again when it prints.

## What is read

| In the file | In the document |
|---|---|
| Text in the letters of Windows, each paragraph with a carriage return and a line feed | Paragraphs. A line feed alone ends one too; a carriage return alone ends nothing, and is told |
| How the last paragraph stands, if that has a place after the text | An empty last paragraph |
| Page breaks | A page break before the paragraph that follows |
| Size and font of most of the text | The document's defaults |
| Bold, italic, underline | The same |
| Raised and lowered letters | Raised by as many half points as the file says. They have the smaller size already |
| Fonts with "Cyr", "CE", "Greek", "Tur" or "Baltic" in their names, and those of the Far East | Text in the character set of that country |
| What sort of letters a font has | With the document, if its name does not say as much |
| Text in Symbol, Wingdings and the like | The codes, at U+F000 and up, with the font |
| Code 31 | A place where a word may be parted |
| Code 11 | A new line in the same paragraph. Write has none, but Word leaves its own in files that it makes |
| Other control characters | Nothing. That is told |
| Alignment, indents, line spacing, tab stops | The same. Room before and after a paragraph has a place in the file, but Write ignores it, and so does the reader |
| The paper and its margins, the number of the first page | The section |
| Header and footer, and which of their paragraphs are on the first page | The same; a first page that differs has those that are on it |
| The page number in them | A field |
| Pictures of Windows 3.0: metafiles and bitmaps | A paragraph with the picture, at its size as it was scaled |
| Objects of Windows 3.1 | What they show: a metafile or a bitmap. The object itself is left out, and that is told unless it is only a picture |

Bitmaps in these files are made for one kind of screen. They become bitmaps for any screen. The colours of one with 256 colours are not in the file: the twenty of Windows itself are known, and the others become shades of grey.

Paper on which the text cannot stand, which one damaged file has, becomes Letter with Write's own margins, and that is told.

## What is written

A file that the Write of Windows 3.0 can read too, unless there is a bitmap in it. What Write has no place for is told as a loss, but its words stay:

- a table's rows are lines with tabs where the cells begin;
- a footnote comes after the paragraph that names it, and an endnote after the text, with their numbers as digits;
- fields in the text are what they showed last, if the document says so; the page number stays one in headers and footers;
- there is one header and one footer: of several, the first that says something. Of a first page with its own header, those paragraphs stay that the other pages have too;
- a paragraph with a picture, a new line or a page break in it is parted there;
- sections have the paper of the first one, and their indents make up for other margins;
- hidden text is shown.

Metafiles and Windows' own bitmaps are the only pictures. Others are left out.

Superscript and subscript become letters that are two points smaller and a seventh of their size higher or lower, as Write makes them. Line spacing is the nearest of one, one and a half and two lines. Right tabs are decimal ones, centred tabs
left ones, and there are at most twelve. Leaders, room between paragraphs, colours, lines through text and languages are left out. Lengths are whole twips, which is not counted as a loss.

Letters that are not in the set of the West go to the font that Windows has for their country, such as "Arial CYR", and that is told. If no set has them they become question marks.

Other programs have a tab stop at the left edge of a paragraph whose first line hangs out. Whether Write has one is not known. So the writer adds it to a paragraph with tabs, unless there is a stop there or nearly there.

## Where the description is wrong or silent

This was seen in the files.

- The number of the first page is in bytes 7 and 8 of what is said of the paper. A note by others in the description has it in 1 and 2.
- The footer's usual place is 14,760 twips from the top of the paper, not 15,760.
- The indents of headers and footers count from the edges of the paper, but their tab stops from the left margin, like those of the text.
- What is said of the last paragraph goes one or two bytes further than the text.
- A picture with an alignment of its own stands by that. How far it is from the left is said too, but for the size that it had before it was scaled.
- The scale of a picture is of the size that is said beside it. LibreOffice does not look at it.
- Some programs call text a picture, and Word puts the headers of later sections among the text. The first is read as text, and the second is left out and told.

## On what this rests

On 2026-12-28:

- 60,000 random documents written, read, and written and read again: what Write has a place for stays the same. As many damaged files are read without harm. By themselves the tests take fewer; `DOCMELEON_SEEDS` and `DOCMELEON_FROM` set how many.
- 374 files of others, from many countries. All are read, 323 of them without any loss. Of the rest, 31 have objects, 22 have control characters, one has headers among its text, and one is damaged. Written and read again 339 are
  the same document. In the others the stop at the left edge is new, a new line from Word became a paragraph, or a picture is a fraction of a point larger or smaller.
- Saved as .docx, RTF, OpenDocument text, WordPerfect and WriteNow, all 374 keep all their words.
- LibreOffice 26.2 opens Write's files. Of 110, as they are and as this library writes them, 100 have every word in the same place. The others have control characters, pictures, or headers among the text (above).
- Of the same 110 saved as .docx, 55 have the same words on every line in LibreOffice, if letters are set closer in pairs in both, as it does with Write's files. In 38 of the others it takes another font in place of one that
  the computer did not have. In the rest, lines differ in width by a point or two. LibreOffice also leaves a line more between header and text in some of Write's own files.
- 26 files of Word for DOS with the same start are refused.

Not tested: Write itself, and whether it opens what is written here. No file with a bitmap in four planes was found; that part rests on the description of such bitmaps.
