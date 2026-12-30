# Pictures: PICT, WMF, WPG, GEM, bitmaps of Windows and of the Amiga

Documents of old programs hold pictures that programs of today do not show. This library keeps their bytes, and `docmeleon-pictures` makes something of them that every
program knows. It is asked for; nothing is converted by itself: `docmeleon::convert_pictures` does it for the pictures of a document, by the kinds that the program which asks
can show. The sources are in [PROVENANCE.md](../PROVENANCE.md).

| Kind | What it is |
|---|---|
| PICT | QuickDraw's pictures, of the Macintosh, versions 1 and 2, with or without the 512 bytes that a file has before it |
| WMF | Windows metafiles, with or without the header of a file |
| WPG | WordPerfect's graphics, version 1 (WordPerfect 5) and version 2 (WordPerfect 6 and later) |
| GEM | Metafiles of GEM, the desktop of the Atari and of programs for DOS such as Ventura Publisher |
| IMG | Bitmaps of GEM with 1 to 8, 16, 24 or 32 planes, also those with a palette (`XIMG`). They become PNG |
| DIB | Bitmaps of Windows of 1 to 32 bits, packed or not, with or without the header of a file. They become PNG |
| ILBM | Bitmaps of the Amiga: forms of IFF with 1 to 8 or 24 bits for a dot, packed or not. They become PNG |

`convert(kind, data, &limits)` gives the picture, its size if it says so itself, and what was lost.

| The picture | What it becomes |
|---|---|
| Nothing but bitmaps on one grid that fill it: one, one cut in bands, or one with a mask | PNG, with as few colours as it has and as many dots as it had. A mask becomes holes |
| Nothing but one photograph of QuickTime's in JPEG | That JPEG, byte for byte |
| All others | SVG |

An SVG has the shapes as shapes, text as text with the name of its font, and bitmaps as PNG or JPEG inside it. Its measures are those of the picture, and its size is in points. It
stretches to the place it gets, as those pictures do. It draws nothing that the picture does not say: there is no white paper behind it. Fonts are not in it: text in a font that
is not there gets another, but if the picture says how long the text is, it is made to fit.

What cannot be said is told as a loss of a picture: dropped, replaced or approximated. A picture that breaks off is shown as far as it goes, and that is told as damage.

## PICT

| In the picture | In the SVG |
|---|---|
| Rectangles, round ones, ovals, arcs, polygons and regions: framed, painted, erased, turned round, filled | The same shapes. A frame lies inside its shape, as wide as the pen |
| Lines | What the pen touches on its way: it hangs below and to the right of its place |
| Patterns of eight by eight dots, and patterns with colours | Patterns, laid from the corner of the picture |
| Bitmaps of 1 to 32 bits, packed or not, with a region as a mask | PNG |
| The ways to put down (copy, or, exclusive or, bic and their opposites; blend, transparent) | Holes where nothing is put down. What turns round what lies below it needs a program that knows blending of CSS, and is told |
| Clip regions, the origin that moves | Clip paths |
| Text, with font, size, style, colour, room between letters and words, and a scale | Text. The names of fonts are in the picture or, by their numbers, those of Apple |
| A picture drawn for more than 72 dots to an inch | Its own frame, in which it is drawn, fills the size on paper |
| Compressed QuickTime: JPEG | The photograph; the text that QuickTime puts there for who has no QuickTime is passed over |
| Compressed QuickTime in another way | What the picture has for who has no QuickTime. That is told |
| PostScript in comments | Nothing: QuickDraw has drawn the same for screens |

The eight colours of before Color QuickDraw are those that Color QuickDraw shows for them.

## WMF

| In the picture | In the SVG |
|---|---|
| Pens, brushes, hatches, patterns of bitmaps, and the table they are in | Strokes, fills and patterns. Hatches are 8 dots of a screen apart |
| Lines, polygons, rectangles, ellipses, arcs, pies and chords | The same shapes |
| Bitmaps with 1 to 32 bits, also packed (RLE), put down with one of the 256 raster operations | PNG. Known are: as they are, turned round, darkened (and), lightened (or), exclusive or, and the ones that only fill. A mask (and) with a picture after it (or, exclusive or) becomes one picture with holes. For others the picture is as it is, and that is told |
| Text, with the widths of its letters, how it is aligned, turned and underlined, in the character sets of Windows | Text of that length. Signs of Symbol and Wingdings are characters of Unicode |
| Window, viewport and the map between them; the states that are kept | Places in the picture |
| Clipping by rectangles and regions | Clip paths |
| Filling until another colour comes, and what is copied from the screen | Nothing, which is told |
| Escapes, for printers and for an EMF inside | Nothing |

A metafile says how large it is only in the header that a file has. A document has that by itself, so the size is an `Option`.

## ILBM

A dot has a number of a colour, or is a colour itself if it has 24 bits. If the mode of the screen says so, the numbers from 32 on are colours that are half as light, or a
dot changes red, green or blue of the dot to the left of it (HAM, with 6 or 8 bits). Without a mode 6 bits with 16 colours or fewer are taken for that. Colours of four bits
become colours of eight. A mask, or a number that shows nothing, becomes holes.

The size goes by the screen for which the picture was made: that is 8 inches wide, and a dot need not be as high as it is wide.

## WPG

Version 1 has colours by number and coordinates in 1200ths of an inch. Lines, polygons, rectangles, ellipses and parts of them, curves, both kinds of bitmaps and text are read.
Of text of the later kind the version for WordPerfect 5.0 after it is taken. The ways to draw dashed lines are only named in the description, and so are the patterns; they are drawn like
those of version 2 that are called the same, or by their names. PostScript and marks at points are not drawn, which is told.

In version 2 records hold other records. Read are: lines, B-splines, curves, round rectangles, arcs, shapes of several outlines, groups with their moves and scales, bitmaps in all
eleven formats with colours, packed or not, text in lines and blocks (it is text of WordPerfect 6, with its codes), charts (as they are drawn, not their numbers), pictures
in several forms (the one for showing is taken; a WMF among them is read), layers that do not show, pens with their 16 styles and own ones, and brushes with 32 patterns, own
patterns and gradients. A gradient along a line or in circles is one; in squares it becomes one in circles, and that is told. Not drawn are textures and text along a curve: the text stands
straight.

Some things were settled by real pictures, not by the description:

- The first row of a bitmap is where the second corner of its place is. Many bitmaps are turned over twice, by their corners and by their scale.
- Fills are black until a brush is told.
- The frame is the first of the two rectangles in the first record, the "viewport". The native size that a document of WordPerfect 6 has of its picture is that of the viewport in all of the 42 real cases where the two rectangles differ enough to tell.

## GEM

A metafile is what a program told GEM to draw, call after call. Only files with the lowest byte of a word first were met, also from the Atari, whose own order is the other one.

| In the picture | In the SVG |
|---|---|
| Lines, filled areas, bars, round rectangles, circles, ellipses, arcs and pies | The same shapes. Curves (Bézier) and jumps between points as well, which GEM has since version 3 and the Atari with its later fonts |
| Lines that are broken, thick, round at their ends or with an arrow | Strokes, and a filled arrow |
| The 24 patterns, the 12 kinds of lines, and patterns of the program's own | Patterns of dots of a 75th of an inch. Where a grey is told in thousandths besides, for printers, it is that grey |
| Pens by number and what the program makes of them, and colours that are told at once | Colours |
| The ways to draw: with white, without, the opposite, the white alone | White where the pattern has none, or a hole. What turns round what lies below it needs a program that knows blending of CSS, and is told |
| Text, with font, size, effects, colour, how it is aligned and turned, and how long it is | Text. The numbers of fonts are those of Digital Research; one with another number is told, if its name is not there |
| Marks at points, clipping | Lines, clip paths |
| Marks of programs: groups, shapes, grids, shadows | Nothing: what they are about is drawn by the calls between them |
| The name of a bitmap in another file, filling until another colour comes | Nothing, which is told |

The frame is what the header says is drawn on, or the whole page if it does not say it. Its size comes from the size of the page.

Not all is described. These are guesses: how round a round rectangle is (an eighth of an inch), how large an arrow is, how small the smallest mark at a point, and how high a line of letters is for its
size. Colours that go over into each other, of GEM/4, are not described anywhere that we know of: what the calls 139 to 141 say was seen in eight files, and one that uses them is told as approximated.

A bitmap has rows that are packed, plane after plane. Its colours are those that it brings, or else those of the pens that belong to the planes on a screen of 4, 8 or 16 colours. With more
planes and no colours they are greys.

## Limits

All memory and work is paid for from the `Limits` before it is used, so that a small file cannot ask for a large bitmap, and records in records can be only so deep.

## In documents

On 2026-12-29, of 3,228 documents that this library reads, 636 have pictures. As .docx with `convert_pictures`, all 2,178 PICT and 90 WPG in them became 1,245 PNG, 1,017 SVG and 6 JPEG.
239 of the documents were laid out by LibreOffice 26.2 with the old pictures and with the new ones: all have as many pages as before, and 208 look the same. Of the other 31 the 18 that
differ most were looked at. There the new ones show what is missing with the old ones: whole pictures of WordPerfect, fills, photographs, lines and text.

On 2026-12-30 196 metafiles and 166 bitmaps of GEM from many discs, and 188 different metafiles out of documents of Atari Works, were converted and looked at. In 94 bitmaps in black and white all
dots are as `gemtopnm` has them.

Not tested: Word, and the programs that the pictures are from.
