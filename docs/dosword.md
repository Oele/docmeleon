# Word for DOS

What this library makes of the documents of Microsoft Word for DOS, versions 1 to 6, and where it had to choose. The sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

A `.DOC` is a row of pages of 128 bytes, like a file of [Windows Write](write.md), which came from it: the text, how its characters look, how its paragraphs stand, and then what Write has not: footnotes, places with names, divisions and a
summary. Files start with `31 BE`. Write has the number of its pages where Word has 0; `is_dos_word` looks at that. Word's style sheets and glossaries start the same too, but say in another place what they are, and are refused.

`File::parse` keeps every byte, and `to_bytes` gives the same file. `File::parts` takes it apart, and `File::from_parts` makes a file of parts. Lists of printed pages and of headers, which Word makes again by itself, are not among them.

The copy that Word keeps by itself while one types, for after a power cut, has the changes behind the old text. It gives `Error::UnsupportedVersion`. None was found.

## What is read

| In the file | In the document |
|---|---|
| Text in the letters of DOS, by the code page that the file says. One that says none is taken for American (437) | Paragraphs |
| The codes below 32, where they mean nothing to Word | The signs that DOS shows for them, such as § and ► |
| Code 196, which is a hyphen that parts no word and also a line to draw with | A line if there are more than two or if other lines are beside it, else the hyphen |
| Carriage returns without a line feed, from files that lost these | A new line in the same paragraph. That is told |
| Styles | A style with the name that Word gives it, such as "Heading Level 1". What it looks like is in another file, the style sheet, so nearly nothing is known of it. That is told once for each |
| Text and paragraphs that have a style and nothing else | Courier New of 12 points, six lines to the inch, as Word has without a style sheet |
| Fonts, by number | Courier New, Arial, Times New Roman, Script and Symbol, by the kind that a number is of. Only Word's file for the printer knows which font it was. If it is not the first of its kind, that is told |
| Bold, italic, underlined once or twice, struck through, capitals, hidden, colours | The same |
| Raised and lowered letters | Superscript and subscript |
| Line spacing | As it is said, but if the letters are higher than their lines, the lines are as high as the letters |
| Indents, room above and below, tab stops with their leaders, lines around paragraphs and shades behind them, what stays on a page | The same |
| Footnotes, and those at the end of a division | Footnotes and endnotes. They are counted anew in each division |
| Remarks | Footnotes. That is told |
| The number and the date of the page, the time | Fields |
| Numbers that Word counts, and numbers from elsewhere | Fields as later versions of Word have them: `SEQ`, `PAGEREF` |
| Divisions | Sections |
| Page numbers that a division has by itself | A paragraph in the header or the footer |

**Headers and footers** are paragraphs of the text that say on which pages they are: odd ones, even ones, the first one of the division. They hold from where they stand until the next one, so also over a change of division. Several below each other add up. If one says "odd and first" and another "even and first", the first page has the one for its number. If there is text before one on the same page, it holds from the next page on; that is a new section which goes on on the same page.

Left out, and told: that a paragraph stands in a fixed place or beside another one, numbers of lines, the number of the next page, that text is new, and who typed the document. Pictures are other files, which the text names in hidden letters; it stays text.

## What is written

A file as Word 5 has it. What it has no place for is told as a loss, but its words stay:

- a table's rows are lines with tabs where the cells begin;
- styles have only Word's own names, and what a style says is said by the paragraphs that have it. A paragraph with nothing but one of Word's own styles has just that, so Word's style sheet says what it looks like;
- fonts become the first of their kind;
- fields that Word does not have are what they showed last;
- notes in headers and in other notes, and pictures, are left out. Footnotes and endnotes in one section all go where the first of them goes;
- lists have their numbers as text.

The code page is the one that has the most of the document's letters, of ten that Word was sold with. A letter that it does not have loses its mark, or becomes something that looks nearly the same, such as straight quotes for curly ones; else it is a question mark. All of that is told.

Line spacing in parts of a line is a number of points, with a fifth of the letters' size between lines. Shades are percents of the one of eight colours that is nearest. Lengths are whole twips, which is not counted as a loss.

## What the description does not say

- Paragraphs that say that they have a style do so even if other things are said too; those do not hold. LibreOffice does look at some of them.
- The indents of a header count from the edges of the paper, but for the room for binding, if the paragraph does not say that they count from the margins. Its tab stops count from the margin, as in Write. This was concluded from two files, of which the stops only then come out at the edge of the text.
- Most paragraphs that seem to have a place of their own only say how far others should stay away. They stand in their row.
- The mark at the end of a division is a paragraph of its own, but no line on the page.

## On what this rests

On 2026-12-28:

- 63,000 random documents written, read, and written and read again: what Word has a place for stays the same. As many damaged files are read without harm. By themselves the tests take fewer; `DOCMELEON_SEEDS` and `DOCMELEON_FROM` set how many.
- 306 files of others, from Word 5.0 and later by what they say, but for 65 that do not say it. All are read, 160 of them without any loss. In the others it is mostly a font (86), a style (79) or the name of who typed it (51); five are damaged. Written and read again 304 are the same document; the other two lose a style that nothing had.
- Saved as .docx, .doc, RTF, OpenDocument text, WordPerfect and WriteNow they keep all their words.
- LibreOffice 26.2 opens Word's files. Of 92, as they are and as this library writes them, 73 have every word in the same place. Of those that differ most have fonts of other numbers, which LibreOffice shows as other fonts; in the rest it takes headers in another way if they are said in another order. Saved as .docx, 61 of the 92 have all the same letters on their pages. In the others that were looked at, page numbers and headers differ as there are more pages or fewer.

Not tested: Word for DOS itself, and whether it opens what is written here.
