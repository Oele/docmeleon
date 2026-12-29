//! Files made by hand, object by object, as `docs/wordpro.md` has the format: the same document in each kind of file.

#![allow(dead_code, reason = "each test has its own part of it")]

/// The kinds of files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Early,
    Old,
    New,
}

pub(crate) const FORMS: [Form; 3] = [Form::Early, Form::Old, Form::New];

/// The number of an object. The first half stands in a table of the newer kind of file if it is one of [`TIMES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Id(pub(crate) u32, pub(crate) u16);

pub(crate) const TIMES: [u32; 3] = [77, 0x3000_0001, 0x3000_0002];

/// A number for something that a test names. Those that no test names are above 1,000.
pub(crate) const fn id(number: u16) -> Id {
    Id(TIMES[1], number)
}

/// What an object is: its letters, and its number in the newer kind.
type Kind = (&'static [u8; 4], u16);

pub(crate) const PAGE: Kind = (b"Page", 0x8f);
pub(crate) const HEADER: Kind = (b"HdrL", 0x8b);
pub(crate) const FOOTER: Kind = (b"FtrL", 0x8c);
pub(crate) const FRAME: Kind = (b"Fram", 0x8d);
pub(crate) const GROUP: Kind = (b"GrpL", 0x6c);
pub(crate) const TABLE_FRAME: Kind = (b"STbL", 0x6d);
pub(crate) const CONTENTS_FRAME: Kind = (b"Tstl", 0x95);
pub(crate) const BESIDE_FRAME: Kind = (b"SPCL", 0xae);
pub(crate) const TABLE_LAYOUT: Kind = (b"TbLy", 0x1f);
pub(crate) const BESIDE_LAYOUT: Kind = (b"PCLy", 0xce);
pub(crate) const HEADING_LAYOUT: Kind = (b"TbHL", 0x75);
pub(crate) const CELL: Kind = (b"CelL", 0x12);
pub(crate) const JOINED_CELL: Kind = (b"CnCL", 0x1c);
pub(crate) const COVERED_CELL: Kind = (b"HnCL", 0x1d);
const ROW: Kind = (b"RowL", 0x20);
const HEADING_ROW: Kind = (b"RoHL", 0x76);
const COLUMN: Kind = (b"ColL", 0x23);
const PARAGRAPH: Kind = (b"Para", 0);
const DOCUMENT: Kind = (b"Doc ", 5);
const DIVISION: Kind = (b"DivI", 7);
const STORY: Kind = (b"Stry", 0x0d);
const TABLE: Kind = (b"Tabl", 0x11);
const WHOLE_TABLE: Kind = (b"SuTb", 0x73);
const STYLE: Kind = (b"PSty", 0x17);
const CHARACTER_STYLE: Kind = (b"CSty", 0x6a);
const TABS: Kind = (b"Tab ", 0x26);
const GRAPHIC: Kind = (b"Grph", 0x29);
const OLE: Kind = (b"OleO", 0x36);
const MARK: Kind = (b"SMrk", 0x2d);
const FIELD: Kind = (b"TMrL", 0x57);
const BULLET: Kind = (b"SBul", 0x7f);
const SECTION: Kind = (b"Sect", 0x88);
const DESCRIPTION: Kind = (b"DocD", 0x89);
const SOCKET: Kind = (b"DSox", 0x9b);
/// A piece that is an object of its own in the newer kind.
const PIECE: Kind = (b"    ", 0x40);

/// Lengths are in points of so many parts.
pub(crate) const POINT: i32 = 0x1_0000;

/// A file.
#[derive(Clone, Default)]
pub(crate) struct Made {
    pub(crate) documents: Vec<Doc>,
    pub(crate) styles: Vec<Style>,
    /// Styles for characters: their numbers, names and looks.
    pub(crate) character_styles: Vec<(Id, &'static str, (u16, u16))>,
    /// Frames that the text names, and pages that it goes on with.
    pub(crate) layouts: Vec<Layout>,
    pub(crate) tabs: Vec<(Id, Vec<Tab>)>,
    /// What stands before the paragraphs of a list.
    pub(crate) bullets: Vec<(Id, Vec<Run>)>,
    pub(crate) marks: Vec<(Id, &'static str)>,
    pub(crate) fields: Vec<(Id, &'static str)>,
    /// Whether it begins on the same page, and its page.
    pub(crate) sections: Vec<(Id, bool, Option<Id>)>,
    /// A remark, words to find it by, and who wrote it.
    pub(crate) about: Option<[&'static str; 3]>,
    /// How pictures looked on the screen: a file with a bitmap.
    pub(crate) looked: Vec<(Id, Vec<u8>)>,
    /// Whether the main stream is packed. In a file of the newer kind the objects can be too.
    pub(crate) is_packed: bool,
}

/// A document, with those in it.
#[derive(Clone, Default)]
pub(crate) struct Doc {
    pub(crate) fonts: Fonts,
    pub(crate) divisions: Vec<Division>,
    pub(crate) inner: Vec<Doc>,
    /// The number of the paper of a printer, its fields, and whether it lies on its side; its height and width.
    pub(crate) printer: Option<[u16; 5]>,
}

#[derive(Clone, Default)]
pub(crate) struct Division {
    pub(crate) flags: u16,
    pub(crate) file: &'static str,
    pub(crate) page: Option<Layout>,
}

#[derive(Clone, Default)]
pub(crate) struct Fonts {
    pub(crate) names: Vec<&'static [u8]>,
    pub(crate) faces: Vec<Face>,
    pub(crate) attributes: Vec<Attributes>,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Face {
    pub(crate) font: u16,
    pub(crate) size: i32,
    pub(crate) spacing: Option<i32>,
    pub(crate) color: Option<([u8; 3], u16)>,
    pub(crate) behind: Option<([u8; 3], u16)>,
}

/// Bits that are on, those that are said, whether there is a kind of capitals and which, and the same of lines below.
#[derive(Clone, Copy, Default)]
pub(crate) struct Attributes(pub(crate) u16, pub(crate) u16, pub(crate) Option<u8>, pub(crate) Option<u8>);

#[derive(Clone)]
pub(crate) struct Style {
    pub(crate) id: Id,
    pub(crate) name: &'static str,
    pub(crate) base: Option<Id>,
    /// The numbers of attributes and of a face.
    pub(crate) look: (u16, u16),
    pub(crate) stand: Stand,
}

/// How a paragraph stands. All but the kind of the alignment begin with the bits that are on and those that are said.
#[derive(Clone, Default)]
pub(crate) struct Stand {
    pub(crate) alignment: Option<u16>,
    pub(crate) indents: Option<(u16, u16, [i32; 4])>,
    pub(crate) spacing: Option<[Room; 3]>,
    pub(crate) breaks: Option<(u16, u16, &'static str)>,
    pub(crate) levels: Option<(u16, u16, [u16; 2])>,
    pub(crate) tabs: Option<Id>,
    pub(crate) borders: Option<Edges>,
    pub(crate) background: Option<Fill>,
    pub(crate) bullet: Option<(u16, u16, Option<Id>)>,
}

/// Which parts hold, the kind, the length and the lines.
pub(crate) type Room = Option<(u16, u16, i32, i32)>;

/// Left, right, top and bottom: the kind and the width of a line, and its colour.
#[derive(Clone, Copy, Default)]
pub(crate) struct Edges(pub(crate) [Option<(u16, i32, [u8; 3])>; 4]);

/// The kind of a pattern, and two colours with whether they are one.
pub(crate) type Fill = (u16, [([u8; 3], u16); 2]);

/// Where it is, its kind, what fills it, and from where it counts.
#[derive(Clone, Copy)]
pub(crate) struct Tab(pub(crate) i32, pub(crate) u8, pub(crate) u8, pub(crate) u8);

/// A paragraph.
#[derive(Clone, Default)]
pub(crate) struct Para {
    pub(crate) style: Option<Id>,
    pub(crate) runs: Vec<Run>,
    pub(crate) stand: Stand,
    /// It has not all numbers that it can have.
    pub(crate) is_short: bool,
}

#[derive(Clone, Default)]
pub(crate) struct Run {
    pub(crate) kind: u8,
    pub(crate) said: Vec<Said>,
    /// What it names, and what is behind that.
    pub(crate) id: Option<Id>,
    pub(crate) data: Vec<u8>,
}

/// What a run says of itself.
#[derive(Clone, Copy)]
pub(crate) enum Said {
    Look(u16, u16),
    Style(Id),
    Hidden(bool),
    NotAt(u16),
    Language(u16),
    Set(u16),
    Unknown,
}

/// What is in a layout.
#[derive(Clone, Default)]
pub(crate) enum Content {
    #[default]
    None,
    Text(Vec<Para>),
    /// Rows, columns, and how wide those are of which nothing is said.
    Table(u16, u16, i32),
    /// The number of the picture, and its bytes if there are any.
    Picture(Id, Option<Vec<u8>>),
    /// An object of another program.
    Ole,
    /// The text of another layout.
    Same(Id),
}

#[derive(Clone)]
pub(crate) struct Layout {
    pub(crate) kind: Kind,
    pub(crate) id: Option<Id>,
    pub(crate) content: Content,
    pub(crate) base: Option<Id>,
    /// 2 if somebody has set its height.
    pub(crate) flags: u32,
    pub(crate) pages: u16,
    pub(crate) from: u16,
    /// Width, height, left and top.
    pub(crate) size: Option<[i32; 4]>,
    /// Left, top, right and bottom.
    pub(crate) margins: Option<[i32; 4]>,
    pub(crate) columns: Option<Vec<[i32; 2]>>,
    pub(crate) borders: Option<Edges>,
    pub(crate) fill: Option<Fill>,
    pub(crate) relation: Option<(u8, u8, i32)>,
    /// The kind, the width and the height, and where it begins.
    pub(crate) scale: Option<(u16, [i32; 4])>,
    /// Of a cell: its row and its column, and how many it goes over.
    pub(crate) place: [u16; 2],
    pub(crate) span: [u16; 2],
    pub(crate) within: Vec<Layout>,
    /// Of a table: its rows, and the columns of which the width is said.
    pub(crate) rows: Vec<Row>,
    pub(crate) widths: Vec<(u16, i32)>,
}

#[derive(Clone, Default)]
pub(crate) struct Row {
    pub(crate) id: Option<Id>,
    pub(crate) height: i32,
    pub(crate) cells: Vec<Layout>,
    /// Of a row in a heading: the one that it is.
    pub(crate) repeats: Option<Id>,
}

/// A piece of text.
pub(crate) fn run(text: impl AsRef<[u8]>, said: &[Said]) -> Run {
    Run { kind: 2, said: said.to_vec(), data: text.as_ref().to_vec(), ..Run::default() }
}

/// Something that is not text, with its data.
pub(crate) fn other(kind: u8, data: &[u8]) -> Run {
    Run { kind, data: data.to_vec(), ..Run::default() }
}

/// Something that names an object, with what is behind the name.
pub(crate) fn named(kind: u8, id: Id, data: &[u8]) -> Run {
    Run { id: Some(id), ..other(kind, data) }
}

/// The end of a paragraph.
pub(crate) fn end() -> Run {
    other(1, &[])
}

pub(crate) fn para(text: &str) -> Para {
    Para { runs: vec![run(text, &[]), end()], ..Para::default() }
}

pub(crate) fn paras(texts: &[&str]) -> Content {
    Content::Text(texts.iter().map(|text| para(text)).collect())
}

pub(crate) fn layout(kind: Kind, content: Content) -> Layout {
    Layout {
        kind,
        id: None,
        content,
        base: None,
        flags: 0,
        pages: 1,
        from: 0,
        size: None,
        margins: None,
        columns: None,
        borders: None,
        fill: None,
        relation: None,
        scale: None,
        place: [0; 2],
        span: [1; 2],
        within: Vec::new(),
        rows: Vec::new(),
        widths: Vec::new(),
    }
}

/// A page with an inch around its text.
pub(crate) fn page(text: Vec<Para>) -> Layout {
    let size = Some([612, 792, 0, 0].map(|side| side * POINT));
    Layout { flags: 2, size, margins: Some([72 * POINT; 4]), ..layout(PAGE, Content::Text(text)) }
}

pub(crate) fn cell(row: u16, column: u16, text: &[&str]) -> Layout {
    Layout { place: [row, column], ..layout(CELL, paras(text)) }
}

/// The frame of a table, with a number for the text, and the table in it.
pub(crate) fn table(number: Id, columns: u16, rows: Vec<Vec<Layout>>) -> Layout {
    let content = Content::Table(rows.len() as u16, columns, 100 * POINT);
    let rows = rows.into_iter().map(|cells| Row { cells, ..Row::default() }).collect();
    let cells = Layout { rows, ..layout(TABLE_LAYOUT, content) };
    let relation = Some((4, 1, 0));
    Layout { id: Some(number), relation, within: vec![cells], ..layout(TABLE_FRAME, Content::None) }
}

/// A document with one text.
pub(crate) fn document(page: Layout) -> Doc {
    Doc { divisions: vec![Division { flags: 1, page: Some(page), ..Division::default() }], ..Doc::default() }
}

impl Made {
    /// A file with this text.
    pub(crate) fn new(text: Vec<Para>) -> Made {
        Made { documents: vec![document(page(text))], ..Made::default() }
    }

    pub(crate) fn page(&mut self) -> &mut Layout {
        self.documents[0].divisions[0].page.as_mut().unwrap()
    }

    pub(crate) fn bytes(&self, form: Form) -> Vec<u8> {
        self.file(form).bytes(self.is_packed)
    }

    pub(crate) fn file(&self, form: Form) -> Writer {
        // The version from which on a layout names one style more.
        let looked = self.looked.clone();
        let mut writer = Writer { form, objects: Vec::new(), pictures: Vec::new(), looked, last: 1000 };
        if let Some(about) = self.about {
            let mut out = writer.out();
            out.u16(1).words("").words("").words("a").words("");
            out.zeros(6);
            if form != Form::New {
                // Letters that no line begins or ends with.
                out.u16(2).bytes(b"!\0?\0").zeros(2).u16(0).zeros(2);
            }
            out.zeros(2);
            about.iter().for_each(|words| _ = out.words(words));
            writer.put(DESCRIPTION, None, out);
        }
        let ids: Vec<Id> = self.documents.iter().map(|_| writer.id()).collect();
        for (at, document) in self.documents.iter().enumerate() {
            let next = ids.get(at + 1).copied();
            writer.document(document, ids[at], next, None);
        }
        self.styles.iter().for_each(|style| writer.style(style));
        for &(id, name, look) in &self.character_styles {
            let mut out = writer.out();
            out.node(None, None, None, None, name).look(look);
            writer.put(CHARACTER_STYLE, Some(id), out);
        }
        writer.layouts(&self.layouts, None);
        for (id, tabs) in &self.tabs {
            let mut out = writer.out();
            out.id(None).early().u16(tabs.len() as u16);
            for Tab(at, kind, leader, from) in tabs {
                out.i32(*at).bytes(&[*kind, *leader, *from, 0, 0, 0, 0]);
            }
            writer.put(TABS, Some(*id), out);
        }
        for (id, runs) in &self.bullets {
            let story = writer.story(&[Para { runs: runs.clone(), ..Para::default() }]);
            let mut out = writer.out();
            out.node(None, None, None, None, "").u16(0).id(Some(story));
            writer.put(BULLET, Some(*id), out);
        }
        for &(id, name) in &self.marks {
            let mut out = writer.out();
            out.node(None, None, None, None, name);
            writer.put(MARK, Some(id), out);
        }
        for &(id, formula) in &self.fields {
            let mut out = writer.out();
            out.node(None, None, None, None, "").zeros(if form == Form::New { 3 } else { 4 });
            out.id(None).id(None).id(None).zeros(10).id(None).id(None).u16(0).words(formula);
            writer.put(FIELD, Some(id), out);
        }
        for &(id, is_on_same_page, page) in &self.sections {
            let mut out = writer.out();
            out.node(None, None, None, None, "Part").id(None).id(None).u16(0);
            out.u16(is_on_same_page.into()).id(page);
            writer.put(SECTION, Some(id), out);
        }
        writer
    }
}

/// The objects of a file while they are made.
pub(crate) struct Writer {
    pub(crate) form: Form,
    pub(crate) objects: Vec<(Kind, Id, Vec<u8>)>,
    pub(crate) pictures: Vec<(Id, Vec<u8>)>,
    looked: Vec<(Id, Vec<u8>)>,
    last: u16,
}

/// The data of an object.
#[derive(Clone)]
pub(crate) struct Out {
    form: Form,
    data: Vec<u8>,
}

impl Out {
    pub(crate) fn bytes(&mut self, bytes: &[u8]) -> &mut Out {
        self.data.extend_from_slice(bytes);
        self
    }

    pub(crate) fn zeros(&mut self, count: usize) -> &mut Out {
        self.data.resize(self.data.len() + count, 0);
        self
    }

    pub(crate) fn u8(&mut self, n: u8) -> &mut Out {
        self.bytes(&[n])
    }

    pub(crate) fn u16(&mut self, n: u16) -> &mut Out {
        self.bytes(&n.to_le_bytes())
    }

    pub(crate) fn u32(&mut self, n: u32) -> &mut Out {
        self.bytes(&n.to_le_bytes())
    }

    pub(crate) fn i32(&mut self, n: i32) -> &mut Out {
        self.bytes(&n.to_le_bytes())
    }

    /// The number that the oldest files have more in some places.
    fn early(&mut self) -> &mut Out {
        if self.form == Form::Early { self.u16(0) } else { self }
    }

    pub(crate) fn id(&mut self, id: Option<Id>) -> &mut Out {
        let time = |id: Id| TIMES.iter().position(|time| *time == id.0);
        match (self.form, id) {
            (Form::New, None) => self.zeros(7),
            (Form::New, Some(id)) => match time(id) {
                Some(at) => self.u8(at as u8 + 1).u16(id.1),
                None => self.u8(0).u32(id.0).u16(id.1),
            },
            (_, None) => self.u16(0xffff),
            (_, Some(id)) => self.u16(1).u32(id.0).u16(id.1),
        }
    }

    /// The first and the last of a row.
    fn ends(&mut self, first: Option<Id>) -> &mut Out {
        self.id(first);
        match self.form {
            Form::Early => self.id(first).u16(0),
            _ if first.is_some() => self.id(first),
            _ => self,
        }
    }

    fn words(&mut self, words: &str) -> &mut Out {
        self.letters(words.as_bytes())
    }

    fn letters(&mut self, letters: &[u8]) -> &mut Out {
        match letters.len() as u16 {
            0 => self.u16(0),
            len => self.u16(len + 2).u16(len).bytes(letters),
        }
    }

    fn node(
        &mut self,
        next: Option<Id>,
        previous: Option<Id>,
        inner: Option<Id>,
        outer: Option<Id>,
        name: &str,
    ) -> &mut Out {
        self.id(next).early().id(previous).early().ends(inner).id(outer).early().words(name)
    }

    /// What a text and a table begin with.
    fn content(&mut self) -> &mut Out {
        self.node(None, None, None, None, "").early().id(None).ends(None).zeros(4).words("");
        match self.form {
            Form::Early => self.u16(0),
            Form::Old => self.id(None).id(None).id(None).u32(0),
            Form::New => self.id(None).id(None).u8(1).id(None).u32(0),
        }
    }

    fn said(&mut self, on: u16, mask: u16) -> &mut Out {
        // With something that a later version added.
        self.u16(1).u16(on).u16(mask).u16(0).u16(3).bytes(b"new").u16(0)
    }

    /// The end of what a property says, or that it says nothing.
    fn added(&mut self) -> &mut Out {
        self.u16(0)
    }

    fn unsaid(&mut self) -> &mut Out {
        self.u16(0).added()
    }

    fn look(&mut self, look: (u16, u16)) -> &mut Out {
        self.zeros(match self.form {
            Form::New => 3,
            Form::Old => 4,
            Form::Early => 6,
        });
        self.zeros(4).u16(look.0).u16(look.1).zeros(6).words("about it")
    }

    fn color(&mut self, color: [u8; 3]) -> &mut Out {
        color.iter().for_each(|part| _ = self.bytes(&[*part; 2]));
        self
    }

    fn lines(&mut self, lines: &Edges) -> &mut Out {
        let sides = lines.0.iter().enumerate().filter(|(_, line)| line.is_some());
        self.u16(sides.map(|(at, _)| 1 << at).sum());
        for (kind, width, color) in lines.0.iter().flatten() {
            let rest = if self.form == Form::New { 2 } else { 10 };
            self.u16(*kind).i32(*width).color(*color).zeros(rest);
        }
        self
    }

    fn fill(&mut self, (kind, colors): &Fill) -> &mut Out {
        self.u16(*kind);
        colors.iter().for_each(|(color, is_none)| _ = self.color(*color).u16(*is_none));
        self.u16(0)
    }
}

impl Stand {
    /// The properties, each with its letters, or none if it says nothing.
    fn properties(&self, form: Form) -> [(&'static [u8; 4], Option<Out>); 9] {
        let make = |on: u16, mask: u16, data: &dyn Fn(&mut Out)| {
            let mut out = Out { form, data: Vec::new() };
            out.said(on, mask);
            data(&mut out);
            out.added();
            out
        };
        let room = |out: &mut Out, room: Room| match room {
            None => _ = out.unsaid(),
            Some((on, kind, amount, lines)) => {
                out.said(on, 0xffff).u16(kind).i32(amount).i32(lines).added();
            }
        };
        let alignment = |kind: u16| make(1, 1, &|out| _ = out.u16(kind).zeros(6));
        let spacing = |[line, above, below]: [Room; 3]| {
            make(0xf, 0xf, &|out| {
                room(out, line);
                if form == Form::New {
                    room(out, None);
                }
                room(out, above);
                room(out, below);
            })
        };
        let indents = |(on, mask, indents): (u16, u16, [i32; 4])| {
            make(on, mask, &|out| indents.iter().for_each(|indent| _ = out.i32(*indent)))
        };
        let borders = |lines: Edges| {
            // Behind the lines come other things, and how far they are from the text: left, right, top and bottom.
            make(1, 1, &|out| {
                out.lines(&lines).zeros(26);
                (1..=4).for_each(|side| _ = out.i32(side * POINT));
                out.zeros(16);
            })
        };
        [
            (b"PAln", self.alignment.map(alignment)),
            (b"PSpc", self.spacing.map(spacing)),
            (b"PIdt", self.indents.map(indents)),
            (b"PBrd", self.borders.map(borders)),
            (b"PBrk", self.breaks.map(|(on, mask, next)| make(on, mask, &|out| _ = out.words(next)))),
            (
                b"PNum",
                self.levels
                    .map(|(on, mask, levels)| make(on, mask, &|out| _ = out.u16(levels[0]).u16(levels[1]))),
            ),
            (b"PTab", self.tabs.map(|id| make(1, 1, &|out| _ = out.id(Some(id))))),
            (b"PBak", self.background.map(|fill| make(1, 1, &|out| _ = out.fill(&fill)))),
            (b"PBlt", self.bullet.map(|(on, mask, id)| make(on, mask, &|out| _ = out.id(id)))),
        ]
    }
}

impl Writer {
    pub(crate) fn out(&self) -> Out {
        Out { form: self.form, data: Vec::new() }
    }

    fn id(&mut self) -> Id {
        self.last += 1;
        // The first half of these is not in the table.
        if self.last.is_multiple_of(7) {
            Id(5, self.last)
        } else {
            Id(TIMES[self.last as usize % 2 + 1], self.last)
        }
    }

    pub(crate) fn put(&mut self, kind: Kind, id: Option<Id>, out: Out) -> Id {
        let id = id.unwrap_or_else(|| self.id());
        self.objects.push((kind, id, out.data));
        id
    }

    /// Something that is an object of its own in the newer kind.
    fn piece(&mut self, piece: Option<Out>) -> Option<Id> {
        let piece = piece?;
        let mut out = self.out();
        out.id(None).id(None).bytes(&piece.data);
        Some(self.put(PIECE, None, out))
    }

    fn document(&mut self, own: &Doc, id: Id, next: Option<Id>, outer: Option<Id>) {
        let inner: Vec<Id> = own.inner.iter().map(|_| self.id()).collect();
        // A document's place has the documents beside it and in it.
        let mut place = self.out();
        place.node(next, None, inner.first().copied(), outer, "");
        let place = self.put(SOCKET, None, place);
        let mut out = self.out();
        out.node(None, None, None, None, "Doc").early();
        if self.form == Form::New { out.u8(0) } else { out.id(None) }.u16(0).id(Some(place)).zeros(9);
        if let Some([paper, fields, turn, height, width]) = own.printer {
            // What Windows keeps of a printer, with how long that is before it.
            out.u16(1).u16(68).u16(0);
            let mut name = [0; 32];
            name[..7].copy_from_slice(b"Printer");
            out.bytes(&name).u16(0x030a).u16(1).u16(68).u16(0).u16(fields).u16(0).u16(turn).u16(paper);
            out.u16(height).u16(width).zeros(16);
        }
        let Fonts { names, faces, attributes } = &own.fonts;
        if !faces.is_empty() {
            out.u16(faces.len() as u16);
            faces.iter().for_each(|face| _ = out.face(face));
            out.u16(names.len() as u16);
            names.iter().for_each(|name| _ = out.letters(name).zeros(12));
            out.u32(0).u16(attributes.len() as u16);
            for &Attributes(on, mask, capitals, underline) in attributes {
                let said = u8::from(capitals.is_some()) | u8::from(underline.is_some()) << 1;
                out.u16(on).u16(mask).zeros(2).bytes(&[said, 0]);
                out.bytes(&[capitals.unwrap_or(0), underline.unwrap_or(0), 0, 0]);
            }
        }
        self.put(DOCUMENT, Some(id), out);
        let divisions: Vec<Id> = own.divisions.iter().map(|_| self.id()).collect();
        // The last one stands first in the file.
        for (at, division) in own.divisions.iter().enumerate().rev() {
            let page = division.page.as_ref().map(|page| self.layout(page, None, None, None));
            let before = at.checked_sub(1).map(|at| divisions[at]);
            let mut out = self.out();
            out.node(divisions.get(at + 1).copied(), before, None, Some(id), "Body").early().id(None);
            out.u16(division.flags).words(division.file).words("").words("").id(page);
            self.put(DIVISION, Some(divisions[at]), out);
        }
        for (at, document) in own.inner.iter().enumerate() {
            self.document(document, inner[at], inner.get(at + 1).copied(), Some(id));
        }
    }

    /// Layouts beside each other, and the number of the first.
    fn layouts(&mut self, all: &[Layout], outer: Option<Id>) -> Option<Id> {
        let ids: Vec<Id> = all.iter().map(|own| own.id.unwrap_or_else(|| self.id())).collect();
        for (at, own) in all.iter().enumerate() {
            // Those that the text names stand in no row.
            let next = ids.get(at + 1).copied().filter(|_| outer.is_some());
            self.layout(own, Some(ids[at]), next, outer);
        }
        ids.first().copied()
    }

    pub(crate) fn story(&mut self, paragraphs: &[Para]) -> Id {
        let ids: Vec<Id> = paragraphs.iter().map(|_| self.id()).collect();
        let story = self.id();
        for (at, own) in paragraphs.iter().enumerate() {
            let before = at.checked_sub(1).map(|at| ids[at]);
            self.paragraph(own, ids[at], [ids.get(at + 1).copied(), before, Some(story)]);
        }
        let mut out = self.out();
        out.content();
        match self.form {
            Form::Early => out.id(ids.first().copied()).u16(0).id(ids.last().copied()).u16(0),
            _ => out.ends(ids.first().copied()),
        };
        self.put(STORY, Some(story), out)
    }

    fn paragraph(&mut self, own: &Para, id: Id, [next, before, story]: [Option<Id>; 3]) {
        const SHORT: u16 = 1;
        const NOTICE: u16 = 2;
        let is_new = self.form == Form::New;
        let mut out = self.out();
        out.id(next).early().id(before);
        let flags = if own.is_short { SHORT } else { 0 } | if is_new { NOTICE } else { 0 };
        if is_new {
            out.u8(flags as u8)
        } else {
            out.u16(flags)
        };
        if !own.is_short {
            out.u32(0);
        }
        if is_new || !own.is_short {
            out.id(None).u16(0).id(None).u16(0);
        }
        out.u16(0).id(own.style);
        if !own.is_short {
            out.zeros(8);
        }
        out.id(story);
        if !own.is_short {
            if !is_new {
                out.id(None);
            }
            out.u16(0);
        }
        for run in &own.runs {
            out.u8(run.kind | if run.said.is_empty() { 0 } else { 0x80 }).u8(0);
            if !run.said.is_empty() {
                run.said.iter().for_each(|said| _ = out.of_run(*said));
                out.u8(0);
            }
            let mut data = self.out();
            if let Some(id) = run.id {
                data.id(Some(id));
            }
            data.bytes(&run.data);
            out.u16(data.data.len() as u16).bytes(&data.data);
        }
        out.u8(0);
        for (letters, property) in own.stand.properties(self.form) {
            let Some(property) = property else { continue };
            let data = if is_new && letters != b"PBlt" {
                let mut data = self.out();
                data.id(self.piece(Some(property)));
                data
            } else {
                property
            };
            out.bytes(letters).u16(data.data.len() as u16).bytes(&data.data);
        }
        out.bytes(b"SEnd");
        self.put(PARAGRAPH, Some(id), out);
    }

    fn style(&mut self, own: &Style) {
        let mut out = self.out();
        out.node(None, None, None, None, own.name).look(own.look);
        let [alignment, spacing, indents, borders, breaks, levels, tabs, background, bullet] =
            own.stand.properties(self.form).map(|(_, property)| property);
        let rest = [alignment, spacing, indents, borders, breaks, levels, tabs];
        if self.form == Form::New {
            out.said(0, 0).zeros(2).added().unsaid().id(None).id(self.piece(background)).u16(0);
            out.id(own.base).added();
            rest.into_iter().for_each(|piece| _ = out.id(self.piece(piece)));
        } else {
            let inline = |out: &mut Out, piece: Option<Out>| match piece {
                Some(piece) => _ = out.bytes(&piece.data),
                None => _ = out.unsaid(),
            };
            out.said(0, 0).zeros(2).added().unsaid().said(0, 0).zeros(36).added();
            inline(&mut out, background);
            match self.form {
                Form::Early => out.zeros(14),
                _ => out.u16(0).id(own.base).added(),
            };
            rest.into_iter().for_each(|piece| inline(&mut out, piece));
        }
        out.unsaid();
        match bullet {
            Some(bullet) => out.bytes(&bullet.data),
            None => out.unsaid(),
        };
        self.put(STYLE, Some(own.id), out);
    }

    /// What layouts, rows and columns begin with.
    fn head(&self, next: Option<Id>, inner: Option<Id>, outer: Option<Id>, flags: u32) -> Out {
        let mut out = self.out();
        out.node(next, None, inner, outer, "");
        match self.form {
            Form::Early => out.u16(0).id(None),
            Form::Old => out.ends(None),
            Form::New => out.u8(0),
        };
        out.zeros(10).u32(flags).zeros(8).id(None).id(None).u16(0);
        out
    }

    fn content(&mut self, own: &Content) -> Option<Id> {
        Some(match own {
            Content::None => return None,
            Content::Same(id) => *id,
            Content::Text(paragraphs) => self.story(paragraphs),
            Content::Table(rows, columns, width) => {
                let mut out = self.out();
                out.content().u16(*rows).u16(*columns).i32(20 * POINT).i32(*width);
                self.put(TABLE, None, out)
            }
            Content::Picture(id, data) => {
                self.pictures.extend(data.clone().map(|data| (*id, data)));
                self.put(GRAPHIC, Some(*id), self.out())
            }
            Content::Ole => self.put(OLE, None, self.out()),
        })
    }

    pub(crate) fn layout(&mut self, own: &Layout, id: Option<Id>, next: Option<Id>, outer: Option<Id>) -> Id {
        let id = id.or(own.id).unwrap_or_else(|| self.id());
        let inner = if own.rows.is_empty() {
            self.layouts(&own.within, Some(id))
        } else {
            let ids: Vec<Id> = own.rows.iter().map(|row| row.id.unwrap_or_else(|| self.id())).collect();
            for (at, row) in own.rows.iter().enumerate() {
                let inner = self.layouts(&row.cells, Some(ids[at]));
                let mut out = self.head(ids.get(at + 1).copied(), inner, Some(id), 0);
                out.words("").u16(0).u16(at as u16).i32(row.height);
                if row.repeats.is_some() {
                    out.u32(0).id(row.repeats);
                }
                let kind = if row.repeats.is_some() { HEADING_ROW } else { ROW };
                self.put(kind, Some(ids[at]), out);
            }
            ids.first().copied()
        };
        let ids: Vec<Id> = own.widths.iter().map(|_| self.id()).collect();
        for (at, (number, width)) in own.widths.iter().enumerate() {
            let mut out = self.head(ids.get(at + 1).copied(), None, Some(id), 0);
            out.u16(*number).i32(*width);
            self.put(COLUMN, Some(ids[at]), out);
        }
        let first_column = ids.first().copied();
        let content = if own.kind == TABLE_FRAME || own.kind == CONTENTS_FRAME || own.kind == BESIDE_FRAME {
            Some(self.put(WHOLE_TABLE, None, self.out()))
        } else {
            self.content(&own.content)
        };
        let mut out = self.head(next, inner, outer, own.flags);
        out.words("").u16(0);
        if self.form == Form::New {
            self.newer(own, content, first_column, &mut out);
        } else {
            self.older(own, content, first_column, &mut out);
        }
        self.put(own.kind, Some(id), out)
    }

    /// The pieces that say how something stands: size, scale, margins, borders, fill, columns and relation.
    fn pieces(&self, own: &Layout) -> [(&'static [u8; 4], Option<Out>); 7] {
        let make = |data: &dyn Fn(&mut Out)| {
            let mut out = self.out();
            data(&mut out);
            out
        };
        let numbers = |numbers: &[i32]| make(&|out| numbers.iter().for_each(|n| _ = out.i32(*n)));
        let scale = |(kind, [width, height, left, top]): (u16, [i32; 4])| {
            make(&|out| _ = out.u16(kind).u32(0).i32(width).i32(height).zeros(3).i32(left).i32(top))
        };
        let columns = |columns: &Vec<[i32; 2]>| {
            make(&|out| {
                out.u16(columns.len() as u16);
                columns.iter().flatten().for_each(|n| _ = out.i32(*n));
            })
        };
        [
            (b"LGeo", own.size.map(|[width, height, x, y]| numbers(&[width, height, x, y, 0, 0, 0]))),
            (b"LScl", own.scale.map(scale)),
            (b"LMar", own.margins.map(|margins| numbers(&margins))),
            (b"LBor", own.borders.map(|lines| make(&|out| _ = out.lines(&lines)))),
            (b"LBck", own.fill.map(|fill| make(&|out| _ = out.fill(&fill)))),
            (b"LCol", own.columns.as_ref().map(columns)),
            (b"LRel", own.relation.map(|(kind, at, x)| make(&|out| _ = out.u8(kind).u8(at).i32(x)))),
        ]
    }

    fn newer(&mut self, own: &Layout, content: Option<Id>, first_column: Option<Id>, out: &mut Out) {
        // It names two styles.
        out.id(content).id(own.base).id(None).u8(3);
        out.zeros(4).words("Frame").words("").u16(0).zeros(6).words("Text").u16(0);
        let [size, scale, margins, borders, fill, columns, relation] =
            self.pieces(own).map(|(_, piece)| self.piece(piece));
        [size, scale, margins, borders, fill].iter().for_each(|id| _ = out.id(*id));
        out.added();
        if own.kind == CELL || own.kind == JOINED_CELL {
            out.u16(own.place[0]).u8(own.place[1] as u8).zeros(5).id(None).id(None).u16(0);
            if own.kind == JOINED_CELL {
                out.u16(own.span[0]).u16(own.span[1]);
            }
            return;
        }
        out.u8(0).u8(0).u16(own.pages).u16(own.from).u16(0).u8(1).id(Some(id(999)));
        out.id(columns).id(None).id(None).id(None).added();
        if own.kind == TABLE_LAYOUT || own.kind == BESIDE_LAYOUT {
            out.id(first_column);
        }
        if ![PAGE, TABLE_LAYOUT, BESIDE_LAYOUT, HEADING_LAYOUT].contains(&own.kind) {
            out.u8(0).zeros(7).words("").id(relation);
        }
    }

    fn older(&mut self, own: &Layout, content: Option<Id>, first_column: Option<Id>, out: &mut Out) {
        let is_cell = own.kind == CELL || own.kind == JOINED_CELL;
        if self.form == Form::Old {
            out.u16(is_cell.into()).ends(None);
        } else {
            out.id(None);
        }
        if self.form == Form::Old && is_cell {
            out.u16(0).id(content);
        } else {
            out.u16(own.pages).u16(own.from).zeros(16).id(content);
            out.u16(1).zeros(6).u16(0).id(None).zeros(6);
            out.words("").words("Frame").id(None).words("");
        }
        out.bytes(b"LHie");
        match (self.form, own.base) {
            (Form::Early, base) => out.id(base),
            (_, Some(base)) => out.u16(1).id(Some(base)),
            _ => out.u16(0),
        };
        for (letters, piece) in self.pieces(own) {
            if let Some(piece) = piece {
                out.bytes(letters).bytes(&piece.data);
            }
        }
        out.bytes(b"LSdw").zeros(4).bytes(b"SEnd");
        if own.kind == TABLE_LAYOUT || own.kind == BESIDE_LAYOUT {
            out.u16(2).u16(9).added().id(first_column);
        }
        if is_cell {
            out.added().u16(own.place[0]).u8(own.place[1] as u8).zeros(3);
            if own.kind == JOINED_CELL {
                out.u16(own.span[0]).u16(own.span[1]);
            }
        }
    }

    /// The main stream.
    pub(crate) fn stream(&self, is_packed: bool) -> Vec<u8> {
        let is_new = self.form == Form::New;
        // The magic, and the first object, which has the version in it.
        let mut out = self.out();
        out.bytes(b"LWP7").zeros(22).u32(20).u16(if is_new { 0x0900 } else { 0x0700 }).zeros(18);
        if self.form == Form::Early {
            out.bytes(b"ONdx").zeros(22).u32(6).zeros(6);
        }
        for (at, ((letters, tag), id, data)) in self.objects.iter().enumerate() {
            if is_new {
                let is_packed = is_packed && data.len() > 8;
                let data = if is_packed { pack(data) } else { data.clone() };
                let (size, long) = match data.len() {
                    0..=0xff => (1, 1),
                    0x100..=0xffff => (2, 2),
                    _ => (3, 4),
                };
                // Between the number and the length are one or two bytes.
                let more = at % 2 + 1;
                let flags = (more as u8) << 2 | size << 4 | u8::from(is_packed) << 7;
                let time = TIMES.iter().position(|time| *time == id.0).map_or(id.0 as u8, |at| at as u8 + 1);
                out.u16(*tag).u8(flags).u8(time).u16(id.1).zeros(more);
                out.bytes(&(data.len() as u32).to_le_bytes()[..long]).bytes(&data);
            } else {
                let more = if self.form == Form::Early { 16 } else { 12 };
                out.bytes(*letters).u32(id.0).u16(id.1).zeros(more).u32(data.len() as u32).bytes(data);
            }
        }
        if is_new {
            let mut index = self.out();
            // Two objects, of which the second has its whole number, and where they are; then the times.
            index.u16(2).zeros(6).u8(0xff).zeros(6).zeros(8);
            index.u16(TIMES.len() as u16);
            TIMES.iter().for_each(|time| _ = index.u32(*time));
            let at = out.data.len() as u32;
            out.data[46..50].copy_from_slice(&at.to_le_bytes());
            out.u16(0xffff).u8(1 << 4).zeros(9).u8(index.data.len() as u8).bytes(&index.data);
        }
        out.data
    }

    pub(crate) fn bytes(&self, is_packed: bool) -> Vec<u8> {
        let main = self.stream(is_packed);
        let main = if is_packed { implode(&main) } else { main };
        let name = |id: &Id, kind: char| format!("Gr{:X},{:X}-{kind}", id.1, id.0);
        let mut streams = vec![("WordProData".to_owned(), main)];
        streams.extend(self.pictures.iter().map(|(id, data)| (name(id, 'D'), data.clone())));
        for (id, file) in &self.looked {
            // A head of which the length differs, and how long the file with the bitmap is.
            let head = [&b"X\x01\x01\x18"[..], &vec![0; 62 + usize::from(id.1 % 2) * 8]].concat();
            let data = [&head[..], &(file.len() as u32).to_le_bytes(), file].concat();
            streams.push((name(id, 'S'), data));
        }
        container(&streams)
    }
}

impl Out {
    fn of_run(&mut self, said: Said) -> &mut Out {
        let mut own = Out { form: self.form, data: Vec::new() };
        let key = match said {
            Said::Look(attributes, face) => (own.u16(attributes).u16(face), 1).1,
            Said::Style(id) => (own.id(Some(id)), 3).1,
            Said::Hidden(is_on) => (own.said(is_on.into(), 1), 4).1,
            Said::NotAt(levels) => (own.said(0x10, 0x10).u16(levels), 4).1,
            Said::Language(language) => (own.said(1, 1).u16(language), 5).1,
            Said::Set(set) => (own.u16(set), 8).1,
            Said::Unknown => (own.u16(9), 7).1,
        };
        self.u8(key).u8(own.data.len() as u8).bytes(&own.data)
    }

    fn face(&mut self, face: &Face) -> &mut Out {
        let has = [
            (1, face.size != 0),
            (2, face.color.is_some()),
            (8, face.spacing.is_some()),
            (0x10, face.font != 0),
            (0x20, face.behind.is_some()),
        ];
        let bits = has.iter().filter(|(_, is_said)| *is_said).map(|(bit, _)| bit).sum::<u8>();
        self.u8(bits).u8(0).i32(face.size).i32(face.spacing.unwrap_or(0));
        for color in [face.color, face.behind] {
            let (color, is_none) = color.unwrap_or_default();
            self.color(color).u16(is_none);
        }
        self.u16(0).u16(face.font).u16(0).u16(0)
    }
}

/// A file with these streams, each with its name.
pub(crate) fn container(streams: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut file = b"WordPro\0\0\0\0\0\0\0\0\0".to_vec();
    let mut table = Vec::new();
    let mut entry = |code: u8, numbers: &[u32]| {
        // An entry does not go over the end of a block.
        if table.len() % 1024 + 13 > 1024 {
            table.push(24);
            table.resize(table.len().next_multiple_of(1024), 0xff);
        }
        table.push(code);
        numbers.iter().for_each(|n| table.extend(n.to_le_bytes()));
    };
    let mut places = Vec::new();
    for (name, data) in streams {
        let at = file.len() as u32;
        file.extend(data);
        let name_at = file.len() as u32;
        file.extend(name.as_bytes());
        file.push(0);
        places.push([at, data.len() as u32, name_at, name.len() as u32 + 1]);
    }
    const FIRST: u32 = 0x1_0003;
    for (at, [_, _, name, len]) in (FIRST..).zip(&places) {
        entry(1, &[at, 0x18, 0x19]);
        entry(5, &[*name, *len]);
        // A number in the table itself.
        entry(2, &[0x1a, 0x1b]);
        entry(13, &[7]);
    }
    for (n, (at, [data, len, ..])) in (FIRST..).zip(&places).enumerate() {
        if n == 0 {
            entry(1, &[0x1_0000, at, 1])
        } else {
            entry(2, &[at, 1])
        }
        // One that is long is there in two pieces.
        let first = if *len > 100 { len / 3 } else { *len };
        entry(5, &[*data, first]);
        if first < *len {
            entry(6, &[data + first, len - first]);
        }
    }
    let at = file.len() as u32;
    file.extend(&table);
    file.extend(b"\xa4CM\xa5Hdr\xd7");
    file.extend([0, 0, 0, 4, 1, 0, 5, 0]);
    file.extend(at.to_le_bytes());
    file.extend((table.len() as u32).to_le_bytes());
    file
}

/// Data of the newer kind of which the zeros are only counted.
pub(crate) fn pack(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = data;
    while !rest.is_empty() {
        let count = |is_zero: bool, most: usize, of: &[u8]| {
            of.iter().take(most).take_while(|byte| (**byte == 0) == is_zero).count()
        };
        let zeros = count(true, 64, rest);
        let letters = count(false, 64, &rest[zeros..]);
        let (code, letters) = match (zeros, letters) {
            (1..=8, 1..=8) => (0x40 | (zeros - 1) << 3 | (letters - 1), letters),
            (1, 1..) => (0x80 | (letters - 1), letters),
            (0, _) => (0xc0 | (letters - 1), letters),
            _ => (zeros - 1, 0),
        };
        out.push(code as u8);
        out.extend(&rest[zeros..zeros + letters]);
        rest = &rest[zeros + letters..];
    }
    out
}

/// Data packed as the main stream can be, of which each letter stands by itself.
pub(crate) fn implode(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0, 6];
    let mut held = 0u32;
    let mut count = 0;
    let mut put = |bits: u32, len: u32, out: &mut Vec<u8>| {
        held |= bits << count;
        count += len;
        while count >= 8 {
            out.push(held as u8);
            held >>= 8;
            count -= 8;
        }
    };
    for byte in data {
        put(u32::from(*byte) << 1, 9, &mut out);
    }
    // The length that says that this was all.
    put(0xff01, 16, &mut out);
    put(0, 7, &mut out);
    out
}
