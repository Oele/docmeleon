//! Random files, whole and damaged. `DOCMELEON_SEEDS` says how many, `DOCMELEON_FROM` from which seed on.

#[path = "../../wordperfect/tests/any/mod.rs"]
mod any;

use any::{open_any, seeds, small_limits, weigh};
use docmeleon_abiword::{File, open};
use docmeleon_core::Limits;
use docmeleon_testing::{Random, damage};

/// Properties of letters, paragraphs and tables, right ones and odd ones.
const PROPS: [&str; 62] = [
    "font-family:Arial",
    "font-family:",
    "font-size:12pt",
    "font-size:0pt",
    "font-size:99999999999999999999pt",
    "font-weight:bold",
    "font-weight:700",
    "font-style:italic",
    "font-variant:small-caps",
    "text-transform:uppercase",
    "text-decoration:underline line-through overline",
    "text-position:subscript",
    "color:ff0000",
    "color:#00ff",
    "bgcolor:transparent",
    "display:none",
    "lang:en-US",
    "lang:-none-",
    "text-align:center",
    "margin-left:1in",
    "margin-left:-99999999999999in",
    "text-indent:-0.3in",
    "margin-top:-3pt",
    "line-height:1.5",
    "line-height:12pt+",
    "line-height:0",
    "line-height:-5pt",
    "tabstops:3in/R1,1in/L0,1in/C0,-1in/L0,x/D",
    "widows:2",
    "dom-dir:rtl",
    "background-color:c0c0c0",
    "left-style:1",
    "top-style:3",
    "bot-thickness:0.1pt",
    "right-color:0000ff",
    "default-tab-interval:0.4in",
    "list-style:Numbered List",
    "list-style:Bullet List",
    "list-style:None",
    "list-style:Lower Roman List",
    "list-delim:%L.",
    "list-delim:%L%L",
    "list-delim:x",
    "list-decimal:.",
    "list-decimal:NULL",
    "start-value:4294967295",
    "start-value:0",
    "field-font:Symbol",
    "toc-heading:Contents",
    "frame-type:image",
    "frame-type:textbox",
    "width:1in",
    "height:0.2in",
    "cropl:0.5in",
    "table-column-props:1in/2in//",
    "table-row-heights:1in/0.2in/",
    "table-column-leftpos:-1in",
    "vert-align:50",
    "unknown:thing",
    ";;:",
    "columns:3",
    "page-margin-left:99in",
];

const NAMES: [&str; 8] = ["0", "1", "2", "3", "4", "Normal", "Heading 1", "x"];

/// Things in a paragraph that hold nothing.
const THINGS: [&str; 16] = [
    "list_label",
    "list_label",
    "page_number",
    "page_count",
    "date",
    "time_12hour",
    "footnote_ref",
    "footnote_anchor",
    "word_count",
    "<br/>",
    "<pbr/>",
    "<cbr/>",
    "<image dataid=\"1\"/>",
    "<image dataid=\"2\" props=\"cropl:1in; width:2in\"/>",
    "<embed/>",
    "<x:y xmlns:x=\"z\">a</x:y>",
];

const WORDS: [&str; 12] = [
    "word",
    " ",
    "  ",
    "\t",
    "\n   ",
    "a&amp;b",
    "&#1;",
    "&#146;",
    "é",
    "&bad;",
    "longer words here",
    "<!-- no -->",
];

fn props(random: &mut Random) -> String {
    let count = random.below(5);
    (0..count).map(|_| random.of(&PROPS)).collect::<Vec<_>>().join("; ")
}

fn attributes(random: &mut Random) -> String {
    let mut out = format!(" props=\"{}\"", props(random));
    for name in ["style", "listid", "parentid", "id", "footnote-id", "revision", "strux-image-dataid", "name"]
    {
        if random.one_in(if name == "revision" { 40 } else { 4 }) {
            out += &format!(" {name}=\"{}\"", random.of(&NAMES));
        }
    }
    out
}

fn inlines(random: &mut Random, depth: usize, out: &mut String) {
    for _ in 0..random.below(5) {
        let attributes = attributes(random);
        match random.below(12) {
            0..5 => *out += random.of(&WORDS),
            5 | 6 => {
                let thing = random.of(&THINGS);
                if thing.starts_with('<') {
                    *out += thing;
                } else {
                    *out += &format!("<field type=\"{thing}\"{attributes}/>");
                }
            }
            7 => {
                let kind = random.of(&["start", "end"]);
                *out += &format!("<bookmark type=\"{kind}\" name=\"{}\"/>", random.of(&NAMES));
            }
            _ if depth == 0 => {}
            8 | 9 => {
                *out += &format!("<c{attributes}>");
                inlines(random, depth - 1, out);
                *out += "</c>";
            }
            10 => {
                *out += &format!("<a xlink:href=\"#{}\">", random.of(&NAMES));
                inlines(random, depth - 1, out);
                *out += "</a>";
            }
            _ => {
                let name = random.of(&["foot", "endnote", "frame", "other"]);
                *out += &format!("<{name}{attributes}>");
                blocks(random, depth - 1, out);
                *out += &format!("</{name}>");
            }
        }
    }
}

fn blocks(random: &mut Random, depth: usize, out: &mut String) {
    for _ in 0..random.below(5) {
        let attributes = attributes(random);
        match random.below(9) {
            0 if depth > 0 => {
                *out += &format!("<table{attributes}>");
                for _ in 0..random.below(7) {
                    let [left, top] = [0; 2].map(|_| random.below(4));
                    let [right, bottom] = [left, top].map(|start| start + random.below(3));
                    let place = format!(
                        "left-attach:{left}; right-attach:{right}; top-attach:{top}; bot-attach:{bottom}"
                    );
                    let place = if random.one_in(9) { String::new() } else { place };
                    *out += &format!("<cell props=\"{place}; {}\">", props(random));
                    blocks(random, depth - 1, out);
                    *out += "</cell>";
                }
                *out += "</table>";
            }
            1 if depth > 0 => {
                *out += &format!("<frame{attributes}>");
                blocks(random, depth - 1, out);
                *out += "</frame>";
            }
            2 if random.one_in(4) => *out += &format!("<toc{attributes}/>"),
            3 if random.one_in(4) => inlines(random, depth, out),
            _ => {
                *out += &format!("<p{attributes}>");
                if random.one_in(3) {
                    *out += "<field type=\"list_label\"/>\t";
                }
                inlines(random, depth, out);
                *out += "</p>\n";
            }
        }
    }
}

/// A file with some of everything.
fn file(random: &mut Random) -> Vec<u8> {
    let mut out = String::from(
        "<?xml version=\"1.0\"?>\n<abiword version=\"2.8\" props=\"document-footnote-type:upper\">\n",
    );
    out += "<metadata><m key=\"dc.title\">T</m></metadata>\n<styles>";
    for _ in 0..random.below(5) {
        let [name, based, next] = [0; 3].map(|_| random.of(&NAMES));
        let kind = random.of(&["P", "P", "C"]);
        out += &format!(
            "<s type=\"{kind}\" name=\"{name}\" basedon=\"{based}\" followedby=\"{next}\" props=\"{}\"/>",
            props(random)
        );
    }
    out += "</styles>\n<lists>";
    for _ in 0..random.below(5) {
        let [id, parent] = [0; 2].map(|_| random.of(&NAMES));
        let (kind, start) = (random.below(18), random.below(4));
        let label = random.of(&["%L.", "(%L)", "%L", "x", "NULL"]);
        out += &format!(
            "<l id=\"{id}\" parentid=\"{parent}\" type=\"{kind}\" start-value=\"{start}\" list-delim=\"{label}\" list-decimal=\".\"/>"
        );
    }
    out += "</lists>\n<pagesize width=\"8.5\" height=\"11\" units=\"in\"/>\n";
    for _ in 0..1 + random.below(4) {
        let attributes = attributes(random);
        let header = random.of(&[
            "",
            " header=\"1\"",
            " header-first=\"2\" footer=\"3\"",
            " type=\"header\"",
            " type=\"footer\"",
        ]);
        out += &format!("<section{header}{attributes}>\n");
        blocks(random, 3, &mut out);
        out += "</section>\n";
    }
    out += "<data><d name=\"1\" mime-type=\"image/png\" base64=\"yes\">";
    out += "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGP4DwABAQEAG7buVgAAAABJRU5ErkJggg==";
    out += "</d><d name=\"2\" mime-type=\"image/svg+xml\" base64=\"no\"><![CDATA[<svg/>]]></d></data>\n</abiword>\n";
    out.into_bytes()
}

/// What means something, where it does not belong.
const PIECES: [&[u8]; 24] = [
    b"<",
    b">",
    b"\"",
    b"/>",
    b"</p>",
    b"<p>",
    b"</c>",
    b"<c>",
    b"</section>",
    b"<section>",
    b"<section type=\"header\" id=\"1\">",
    b"<table>",
    b"</table>",
    b"<cell>",
    b"</cell>",
    b"<foot>",
    b"</foot>",
    b"<cell props=\"left-attach:99999999; top-attach:4000000000; bot-attach:1\">",
    b"<![CDATA[",
    b"]]>",
    b"<!--",
    b"&#0;",
    b" listid=\"1\"",
    b"<field type=\"list_label\"/>",
];

/// Whole files are read, and so are damaged ones as far as they go.
#[test]
fn random_files() {
    for seed in seeds(3000) {
        let mut random = Random::new(seed);
        let file = file(&mut random);
        let (document, _) =
            open(&file, &Limits::default()).unwrap_or_else(|error| panic!("seed {seed}: {error}"));
        weigh(&document);
        open_any(open, &file, &format!("seed {seed}"));
        let data = damage(&mut random, &file, &PIECES);
        let Ok(parsed) = File::parse(&data) else { continue };
        assert_eq!(parsed.to_bytes(), data, "seed {seed}");
        open_any(open, &data, &format!("seed {seed}, damaged"));
    }
}

#[test]
fn small_limits_give_an_error() {
    let files: Vec<_> = (0..12).map(|seed| file(&mut Random::new(seed))).collect();
    small_limits(open, &files);
}
