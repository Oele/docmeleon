# Protext

Protext was a word processor for the Amstrad CPC and PCW, Atari ST, Amiga and PC. The library reads its native documents. Names and extensions vary, including `.ptx`, `.doc` and files with no extension.

## Recognising a document

Version 6 begins with two zero bytes and the four letters `PROT`. Older documents consist of text, printer controls and commands. The reader recognises their soft line endings, paired formatting codes and rulers. An older document that contains only ordinary text cannot reliably be distinguished from a text file. Automatic detection checks for these signs in the first or last 8 KiB before examining a long file in full. An explicit Protext read also accepts documents whose only formatting codes lie in the middle. On the CPC, an optional 128-byte AMSDOS header gives the length of the data and carries a checksum. The last CP/M disk record can contain padding after the text.

The five version 6 documents examined use little-endian integers. The word at offset 10 identifies the machine. At offset 18 is the start of the parts, and the two four-byte numbers at offsets 20 and 24 give the start of the text and the end of the file. The parts lie between the header and the text. Each has an eight-byte header giving its total length and type. Part `0B` holds dimensions in units of 1/3600 inch. Parts `0F` and `10` hold style definitions and initial settings as lines of text.

## Text and printing

A hard return starts a new paragraph. A return followed by byte `8A` normally ends a line laid out by the program. The reader joins those lines, keeps hard spaces and hyphens, and removes extra spaces used for justification. One Amiga document uses a lone return for a soft line ending and a line feed for a hard one. Protext changed its control codes over time. In the CPC form the codes stand alone. Some PC files prefix them with zero and later files prefix them with byte `05`.

The same byte may be a different letter on each machine. A version 6 header identifies the machine directly. For earlier files the reader uses the control codes, accented words, currency signs and line drawings to estimate the character set. Later files can also store an accent followed by its base letter.

Lines beginning with `>` can change settings. A ruler puts the left and right margins and tab stops at particular columns. Print commands select margins and line spacing, center text, change page numbers, start a page or a column, and define headers, footers, footnotes and endnotes. A percent sign in a header or footer becomes a page-number field. Separate commands select the styles of the heading and footing. The reader keeps named character styles, typefaces, sizes, bold, italics, underlining, superscript and subscript.

## Limitations

- A printer determines the appearance of some text. The reader approximates proportional spacing, enlarged text, double-struck text and some tab leaders. Layout and the exact positions of page breaks depend on the fonts used for display.
- Figures and text in separate files are reported as omitted. Conditional printing, mail merge, generated lists, printer-specific commands and comments cannot be reproduced from the body text alone.
- Footnotes and endnotes are attached to the preceding paragraph. Their original positions within that paragraph are uncertain. A change to a page setting without a corresponding page boundary may also be reported.
- A file without a machine identifier can contain ambiguous characters, particularly where a later letter shares the number of a PC drawing character.

The reader was checked with 58 distinct documents, five with a version 6 header and 53 without it. Separate tests use constructed examples for page numbering, odd and even headers, styles, notes and character sets. The original Protext programs have not been tested. Source details are in [PROVENANCE.md](../PROVENANCE.md).
