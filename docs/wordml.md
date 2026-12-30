# XML of Word 2003

What this library makes of a document that Word 2003 saved as XML (`.xml`, and often `.doc` when a program made it). The .docx of Word 2007 was made from this format, and most of it is the same. The library reads it, and
writes .docx instead. Microsoft described the format; the sources are in [PROVENANCE.md](../PROVENANCE.md).

## The file

The whole document is one XML file with the element `w:wordDocument` around it, in the vocabulary `http://schemas.microsoft.com/office/word/2003/wordml`. Pictures are in it as Base64. `docmeleon_docx::File::parse` takes such a file as it takes a
.docx, and `File::form` says which it is. `File::names` and `File::part` give the parts that a .docx with the same in it has.

Word 2007 and later save an `.xml` too, and that is something else: the parts of a .docx one after the other, in `pkg:package`. It is a .docx to this library, and all of [what is said of those](docx.md) holds for it.

## How it is read

The file is turned into the parts of a .docx first, element by element, and then the [reader for that](docx.md) reads them. What stands there of what is lost holds here too. These are what differs:

| In Word 2003 | In a .docx |
|---|---|
| Names with hyphens, such as `w:line-rule`, `w:sz-cs` | Capitals: `w:lineRule`, `w:szCs` |
| Words with hyphens or a capital: `at-least`, `dash-small-gap`, `Fixed` | `atLeast`, `dashSmallGap`, `fixed`. Only where one word of a few is meant, so not in names of styles or codes of languages |
| `w:listPr`, `w:ilfo`, `w:hlink`, `w:vmerge`, `w:textFlow`, … | `w:numPr`, `w:numId`, `w:hyperlink`, `w:vMerge`, `w:textDirection`, … |
| `w:lists` with `w:listDef` and `w:list` | A part with `w:abstractNum` and `w:num` |
| `w:nfc`, a code for the kind of numbers | `w:numFmt` with its name. A kind that the document has no word for is told |
| `w:defaultFonts` | The fonts of the defaults. The size is that of a .docx that says none, 10 points |
| A footnote or endnote, where its number stands in the text | A part with the notes, and a reference |
| `w:hdr` and `w:ftr` in what is said of the pages | Parts of their own |
| `aml:annotation` with a type | Bookmarks, changes and comments |
| `w:binData`, a picture in letters, which later ones name again | A part, and what names it |
| `w:compat` with ways to lay a file out that hold | The same, and the other way round for the six that a .docx says when they do not hold. The version is Word 2003's |
| `o:DocumentProperties` | Title, subject, author, keywords and comment |

What Word worked out itself for other programs (`wx:`) is left out, and so are the marks of others around text, but not the text in them.

A text that starts or ends with blanks keeps these if the file says so for all of it (`xml:space`), as Word's own do. In a file that does not, they count if the text is on one line. The description does not speak of this.

Left out without a word: macros, properties that the user made, frames of web pages, the background, and what belongs to editing.

## On what this rests

On 2026-12-30:

- 277 files from 197 public repositories, most of them examples for programs that fill in such files: 172 saved by Word, and the others made by programs. All are read. In 21 of them the XML is not whole, for they are half of a program; that is told. 73 more that are a .docx in one XML
  are read as well.
- LibreOffice made .docx of 250 of them. Where it has a word that this library has not, it is a field that it fills in itself, a second copy of a header, or something that stands beside the text in a file that a program would still have changed. LibreOffice leaves out more:
  notes, changes that were put in, shapes.
- The tests of this library have each of the differences above in a document of both formats, which must give the same.

Not tested: Word.
