//! Snapshot tests for the queries an editor makes: hover, go to definition,
//! type definition, references and the file outline.

use hex_syntax::SourceFile;
use hex_types::{
    analyze, definition, document_symbols, hover, references, type_definition, MemoryLoader,
    NoFiles, PackageLoader, SourceLoc, Symbol,
};

/// `source` with probe lines removed. A probe is a line whose first
/// non-space character is `^`, optionally followed by a label. The column
/// of `^` is a byte offset into the previous source line.
fn probes(text: &str) -> (String, Vec<(u32, String)>) {
    let mut lines = Vec::new();
    let mut marks = Vec::new();
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        if let Some(col) = probe_column(body) {
            if let Some(index) = lines.len().checked_sub(1) {
                let label = body[col + '^'.len_utf8()..].trim().to_string();
                marks.push((index, col, label));
            }
            continue;
        }
        lines.push(body);
    }
    let mut source = String::new();
    let mut starts = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        starts.push(source.len() as u32);
        source.push_str(line);
        if i + 1 != lines.len() {
            source.push('\n');
        }
    }
    let probes = marks
        .into_iter()
        .filter_map(|(index, col, label)| {
            let line = lines[index];
            let offset = starts[index].checked_add(u32::try_from(col).ok()?)?;
            if col > line.len() {
                return None;
            }
            Some((offset, label))
        })
        .collect();
    (source, probes)
}

fn probe_column(line: &str) -> Option<usize> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix('^')?;
    let rest = rest.trim();
    if rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        line.find('^')
    } else {
        None
    }
}

fn dump(text: &str) -> String {
    let (source, probes) = probes(text);
    let file = SourceFile::new("test.hex", source);
    let analysis = analyze(file, &mut NoFiles);
    let mut out = String::new();
    for (offset, label) in probes {
        let title = if label.is_empty() {
            String::new()
        } else {
            format!(" {label}")
        };
        out.push_str(&format!("@{offset}{title}\n"));
        match hover(&analysis, offset) {
            Some(hover) => {
                out.push_str(&format!("  hover: {}\n", hover.text));
                if let Some(doc) = &hover.doc {
                    for line in doc.lines() {
                        out.push_str(&format!("  doc: {line}\n"));
                    }
                }
            }
            None => out.push_str("  hover: -\n"),
        }
        out.push_str(&format!(
            "  def: {}\n",
            show_loc(&analysis, definition(&analysis, offset))
        ));
        out.push_str(&format!(
            "  type: {}\n",
            show_loc(&analysis, type_definition(&analysis, offset))
        ));
        let refs = references(&analysis, offset, true);
        if refs.is_empty() {
            out.push_str("  refs: -\n");
        } else {
            out.push_str("  refs:\n");
            for loc in refs {
                out.push_str(&format!("    {}\n", show(&analysis, loc)));
            }
        }
    }
    if !analysis.diagnostics.is_empty() {
        out.push_str("diagnostics:\n");
        for diagnostic in &analysis.diagnostics {
            out.push_str(&diagnostic.render(&analysis.file));
            out.push('\n');
        }
    }
    out.push_str("symbols:\n");
    write_symbols(&analysis.file, &document_symbols(&analysis), 0, &mut out);
    out
}

fn show_loc(analysis: &hex_types::Analysis, loc: Option<SourceLoc>) -> String {
    match loc {
        Some(loc) => show(analysis, loc),
        None => "-".to_string(),
    }
}

fn show(analysis: &hex_types::Analysis, loc: SourceLoc) -> String {
    let Some(file) = analysis.source(loc.file) else {
        return format!("file {}: no source", loc.file);
    };
    let name = analysis
        .file_name(loc.file)
        .and_then(|name| name.rsplit(['/', '\\']).next())
        .unwrap_or("?");
    let start = file.line_col(loc.span.start);
    let end = file.line_col(loc.span.end);
    format!(
        "{name}:{}:{}-{}:{}",
        start.line, start.col, end.line, end.col
    )
}

fn write_symbols(file: &SourceFile, symbols: &[Symbol], depth: usize, out: &mut String) {
    for symbol in symbols {
        let start = file.line_col(symbol.selection.start);
        out.push_str(&format!(
            "{}{} {} {}:{} {}\n",
            "  ".repeat(depth),
            symbol.kind.label(),
            symbol.name,
            start.line,
            start.col,
            file.slice(symbol.selection)
        ));
        write_symbols(file, &symbol.children, depth + 1, out);
    }
}

#[test]
fn hover_definition_references_and_outline() {
    insta::assert_snapshot!(dump(
        "\
let id = x => x
    ^bind
         ^param
let n = id(1)
        ^use
           ^call
type shape =
     ^ty
  | Circle({radius: float})
  | Square(float)
let area = (s: shape): float =>
            ^s
  switch s {
  | Circle({radius}) => radius * radius
  | Square(side) => side * side
  }
let total = area(Circle({radius: 1.0}))
            ^area
                 ^ctor
let bump = () => {
  let mut count = 0
          ^mut
  count
}
let bad: string = 1
let (left, right) = (1, 2)
     ^left
",
    ));
}

#[test]
fn hover_shows_the_doc_comment() {
    insta::assert_snapshot!(dump(
        "\
/**
The identity function.
It gives its argument back.

## Examples

```hex
id(1) == 1
```
*/
let id = (x: int): int => x
          ^param
    ^def
let n = id(1)
        ^use
/** A color. */
type color =
     ^ty
  | Red
trait Bag = {
      ^trait
  /**
   * The first element,
   * in the style of JSDoc.
   */
  let first: self => int
      ^member
}
/** Not attached. */

let orphan = 1
    ^orphan
/// Three slashes are a comment, not a doc.
let plain = 2
    ^plain
",
    ));
}

#[test]
fn hover_shows_the_doc_of_a_constructor() {
    // FV13b: where it is declared, built and matched.
    insta::assert_snapshot!(dump(
        "\
type status =
  /** Nothing is paid yet. */
  Cart
  ^decl
  /**
   * The provider was asked to charge,
   * and has not answered.
   */
  | AwaitingPayment(int)
    ^payload
  | Paid
    ^bare
let start = AwaitingPayment(1)
            ^expr
let paid = (s: status): bool =>
  switch s {
  | Cart => false
    ^pattern
  | AwaitingPayment(_) => false
  | Paid => true
  }
let empty = Cart
            ^value
",
    ));
}

#[test]
fn traits_in_the_editor() {
    // T98: a trait, its operations with their types, its parameters and
    // `self`, which goes to the trait.
    insta::assert_snapshot!(dump(
        "\
trait Container<'a> = {
      ^trait
                ^param
  let first: self => option<'a>
      ^member
             ^self
                            ^var
  let named: (self, string) => self
      ^two
}
let n = 1
",
    ));
}

#[test]
fn impls_in_the_editor() {
    // T99: an operation of an `impl` has the trait's type with `self` the
    // type; the trait goes to its declaration.
    insta::assert_snapshot!(dump(
        "\
trait Describe = {
  let describe: self => string
}
type point = {x: int}
impl Describe for point = {
     ^trait
  let describe = p => `${p.x}`
      ^member
                 ^param
}
",
    ));
}

#[test]
fn a_module_file_is_not_told_it_lacks_main() {
    let file = SourceFile::new("geometry.hex", "pub let origin = 0\n");
    let analysis = analyze(file, &mut NoFiles);
    assert!(
        analysis
            .diagnostics
            .iter()
            .all(|d| d.message != "this program has no `main`"),
        "{}",
        analysis
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn a_main_that_is_present_is_checked() {
    let file = SourceFile::new("main.hex", "let main = 1\n");
    let analysis = analyze(file, &mut NoFiles);
    let messages: Vec<_> = analysis
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert!(messages.iter().any(|m| m.contains("main")), "{messages:?}");
}

#[test]
fn definition_of_a_name_in_another_file() {
    let main = "let p = Geometry.origin\nlet q = Geometry.origin\n";
    let file = SourceFile::new("main.hex", main);
    let mut loader = MemoryLoader::default();
    loader.files.insert(
        "geometry.hex".to_string(),
        "pub type point = {x: float, y: float}\npub let origin: point = {x: 1.0, y: 2.0}\n"
            .to_string(),
    );
    let analysis = analyze(file, &mut loader);
    assert!(
        analysis.diagnostics.is_empty(),
        "{}",
        analysis
            .diagnostics
            .iter()
            .map(|d| d.render_files(
                &std::iter::once(&analysis.file)
                    .chain(analysis.resolution.files.iter().map(|f| &f.file))
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let origin = main.find("origin").unwrap() as u32;
    let def = definition(&analysis, origin).expect("origin has a definition");
    assert_eq!(analysis.file_name(def.file), Some("geometry.hex"));
    let text = analysis.source(def.file).unwrap().slice(def.span);
    assert_eq!(text, "origin");
    let again = main.rfind("origin").unwrap() as u32;
    assert_eq!(definition(&analysis, again), Some(def));
    let refs = references(&analysis, origin, true);
    assert_eq!(refs.len(), 3, "{refs:?}");
    let hover = hover(&analysis, origin).expect("hover");
    assert_eq!(hover.text, "Geometry.point");
}

#[test]
fn a_stdlib_value_hover_shows_its_doc_comment() {
    let source = "let n = Array.length([])\nlet t = Array.join([\"a\"], \",\")\n";
    let file = SourceFile::new("test.hex", source);
    let analysis = analyze(file, &mut NoFiles);
    for (name, doc) in [
        ("length", "`length(xs)` returns the number of elements."),
        (
            "join",
            "`join(xs, sep)` returns the texts joined with `sep`",
        ),
    ] {
        let at = source.find(name).unwrap() as u32;
        let hover = hover(&analysis, at).unwrap_or_else(|| panic!("{name} has no hover"));
        assert!(
            hover
                .doc
                .as_deref()
                .is_some_and(|text| text.starts_with(doc)),
            "{name} text={} doc={:?}",
            hover.text,
            hover.doc
        );
    }

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib/core/Array.hex");
    let text = std::fs::read_to_string(&path).unwrap();
    let file = SourceFile::new(path.display().to_string(), text.clone());
    let mut loader = PackageLoader::beside(path.parent().unwrap().to_path_buf());
    let analysis = analyze(file, &mut loader);
    let at = text.find("pub let length").unwrap() + "pub let ".len();
    let on_length = hover(&analysis, at as u32).expect("length in its file");
    assert!(
        (on_length.doc.as_deref())
            .is_some_and(|doc| doc.starts_with("`length(xs)` returns the number of elements.")),
        "in file text={} doc={:?} errors={}",
        on_length.text,
        on_length.doc,
        analysis
            .diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>()
            .join("; ")
    );
    let at = text.find("pub let push").unwrap() + "pub let ".len();
    let on_push = hover(&analysis, at as u32).expect("push in its file");
    assert!(
        (on_push.doc.as_deref())
            .is_some_and(|doc| doc.starts_with("`push(xs, value)` adds `value` at the end.")),
        "push text={} doc={:?}",
        on_push.text,
        on_push.doc
    );
}

#[test]
fn definition_of_a_stdlib_value_points_at_its_file() {
    let source = "let n = Math.pi\n";
    let file = SourceFile::new("test.hex", source);
    let analysis = analyze(file, &mut NoFiles);
    let pi = source.find("pi").unwrap() as u32;
    let def = definition(&analysis, pi).expect("pi is defined in the stdlib");
    let name = analysis.file_name(def.file).unwrap();
    assert!(name.ends_with("core/Math.hex"), "{name}");
    assert_eq!(analysis.source(def.file).unwrap().slice(def.span), "pi");
}

#[test]
fn definition_of_a_derive_and_of_its_attributes() {
    // A derive is a name like any other (D151): its module or trait, and
    // the derive an attribute is named after.
    let source = "@deriving(Json, From)\ntype t = Wrap({@Json.key(\"x\") a: int})\n";
    let file = SourceFile::new("test.hex", source);
    let analysis = analyze(file, &mut NoFiles);
    let place = |offset: usize| {
        let def = definition(&analysis, offset as u32).expect("defined in the stdlib");
        let name = analysis.file_name(def.file).unwrap().to_string();
        let text = analysis
            .source(def.file)
            .unwrap()
            .slice(def.span)
            .to_string();
        (name, text)
    };
    let (json, _) = place(source.find("Json").unwrap());
    assert!(json.ends_with("core/Json.hex"), "{json}");
    let (from, text) = place(source.find("From").unwrap());
    assert!(from.ends_with("core/prelude.hex"), "{from}");
    assert_eq!(text, "From");
    let (key, _) = place(source.find("Json.key").unwrap() + 1);
    assert!(key.ends_with("core/Json.hex"), "{key}");
    // `Json` is a derive written in Hex (T413): its hover is the head of
    // the block for the type's shape.
    let hover = hover(&analysis, source.find("Json").unwrap() as u32).expect("a derive");
    assert_eq!(hover.text, "derive Codec for variant");
    let origin = hover.origin.expect("its file");
    assert!(origin.ends_with("core/Json.hex`"), "{origin}");
}

#[test]
fn definition_and_hover_of_a_short_attribute() {
    // D177: `@key` on a type that derives `Json` goes where `@Json.key`
    // goes, and its hover names it in full; `@get` of `Http.Route` goes to
    // the trait.
    let source = "@deriving(Json)\ntype t = {@key(\"x\") a: int}\n\
                  @deriving(Http.Route)\ntype r = | @get(\"/\") Home\n";
    let file = SourceFile::new("test.hex", source);
    let analysis = analyze(file, &mut NoFiles);
    let key = source.find("key").unwrap() as u32 + 1;
    let def = definition(&analysis, key).expect("the derive of `@key`");
    let name = analysis.file_name(def.file).unwrap();
    assert!(name.ends_with("core/Json.hex"), "{name}");
    let shown = hover(&analysis, key).expect("an attribute");
    assert_eq!(shown.text, "@attribute(Field)\nlet key: string => string");
    assert_eq!(
        shown.origin.as_deref(),
        Some("attribute `@Json.key` of `@deriving(Json)`")
    );
    let get = source.find("get").unwrap() as u32;
    let def = definition(&analysis, get).expect("the derive of `@get`");
    let name = analysis.file_name(def.file).unwrap();
    assert!(name.ends_with("hex/Http.hex"), "{name}");
    assert_eq!(analysis.source(def.file).unwrap().slice(def.span), "Route");
    let shown = hover(&analysis, get).expect("an attribute");
    assert_eq!(
        shown.text,
        "attribute `@Http.Route.get` of `@deriving(Http.Route)`"
    );
}

#[test]
fn cursor_just_after_a_name_still_sees_it() {
    let source = "let n = 1\n";
    let file = SourceFile::new("test.hex", source);
    let analysis = analyze(file, &mut NoFiles);
    let end = source.find('n').unwrap() as u32 + 1;
    let hover = hover(&analysis, end).expect("the cursor sits on the end of `n`");
    assert_eq!(hover.text, "int");
}

/// What an editor shows on each `^` probe of `main`, with the files
/// `files` beside it: the hover with what a module name stands for and
/// the module's documentation, then where go to definition leads.
fn module_dump(main: &str, files: &[(&str, &str)]) -> String {
    let (source, probes) = probes(main);
    let mut loader = MemoryLoader::default();
    for (name, text) in files {
        loader.files.insert(name.to_string(), text.to_string());
    }
    let analysis = analyze(SourceFile::new("main.hex", source), &mut loader);
    let mut out = String::new();
    for (offset, label) in probes {
        out.push_str(&format!("{label}\n"));
        match hover(&analysis, offset) {
            Some(hover) => {
                out.push_str(&format!("  hover: {}\n", hover.text));
                if let Some(origin) = &hover.origin {
                    out.push_str(&format!("  is: {origin}\n"));
                }
                for line in hover.doc.iter().flat_map(|doc| doc.lines()) {
                    out.push_str(&format!("  doc: {line}\n"));
                }
            }
            None => out.push_str("  hover: -\n"),
        }
        // A place in the standard library is shown by its text: its line
        // changes whenever the file above it does.
        let def = match definition(&analysis, offset) {
            Some(loc) if analysis.resolution.stdlib_files.contains(&loc.file) => {
                let name = analysis.file_name(loc.file).unwrap_or("?");
                let start = loc.span.is_empty() && loc.span.start == source_base(&analysis, loc);
                match start {
                    true => format!("{name}, at its start"),
                    false => format!("{name}, at `{}`", source_text(&analysis, loc)),
                }
            }
            loc => show_loc(&analysis, loc),
        };
        out.push_str(&format!("  def: {def}\n"));
        let refs = references(&analysis, offset, true).len();
        out.push_str(&format!("  refs: {refs}\n"));
    }
    for diagnostic in &analysis.diagnostics {
        out.push_str(&format!("error: {}\n", diagnostic.message));
    }
    out
}

fn source_base(analysis: &hex_types::Analysis, loc: SourceLoc) -> u32 {
    analysis.source(loc.file).map_or(0, SourceFile::base)
}

fn source_text(analysis: &hex_types::Analysis, loc: SourceLoc) -> &str {
    analysis
        .source(loc.file)
        .map_or("", |file| file.slice(loc.span))
}

#[test]
fn a_module_name_says_what_it_is() {
    // Each module name in a path, in `open` and in a type: a module of the
    // package with its file and the `/*** */` at the top of that file, a
    // built-in module with its path, a core module, and a nested module
    // with its `/** */`. Go to definition leads to the module's file, or
    // to its `module X = {`.
    let geometry = "\
/***
Points in the plane.

Distances are Euclidean.
*/

pub type point = {x: float, y: float}
pub let origin: point = {x: 0.0, y: 0.0}
/** Shapes with corners. */
pub module Shape = {
  pub let sides = 4
}
";
    insta::assert_snapshot!(module_dump(
        "\
open Geometry
     ^open
let p = Geometry.origin
        ^own
               ^justAfter
let q: Geometry.point = p
       ^inType
let n = Geometry.Shape.sides
                 ^nestedInFile
let len = Array.length([1])
          ^core
let home = Env.get(\"HOME\")
           ^builtIn
let log = Http.Middleware.logger
          ^first
               ^second
let top = I32.maxValue
          ^fromTemplate
/** Things of this file. */
module Local = {
  let one = 1
}
let l = Local.one
        ^nestedHere
trait Bag = {
  let first: self => int
}
let f = Bag.first
        ^trait
let missing = Geometry.nowhere
              ^withAnError
",
        &[("shapes/Geometry.hex", geometry)],
    ));
}

#[test]
fn references_of_a_value_are_not_its_module() {
    // The module names of a path are kept apart from the uses of values
    // and types: `origin` is used twice and bound once, as it was, and a
    // module name has no references.
    let main = "let p = Geometry.origin\nlet q = Geometry.origin\n";
    let mut loader = MemoryLoader::default();
    loader.files.insert(
        "geometry.hex".to_string(),
        "pub let origin = 1\n".to_string(),
    );
    let analysis = analyze(SourceFile::new("main.hex", main), &mut loader);
    let origin = main.find("origin").unwrap() as u32;
    let refs = references(&analysis, origin, true);
    assert_eq!(refs.len(), 3, "{refs:?}");
    for loc in &refs {
        assert_eq!(analysis.source(loc.file).unwrap().slice(loc.span), "origin");
    }
    assert!(references(&analysis, 9, true).is_empty());
    assert_eq!(&main[8..16], "Geometry");
    assert_eq!(analysis.resolution.module_uses.len(), 2);
    // The hover of the value is still its type.
    assert_eq!(hover(&analysis, origin).unwrap().text, "int");
    assert_eq!(hover(&analysis, origin).unwrap().origin, None);
}

#[test]
fn definition_and_hover_of_a_derive_written_in_hex() {
    // T411 (D329): in `@deriving(Check)`, a derive written in Hex goes to
    // its block for the type's shape; its attribute, short or in full,
    // goes to the attribute's `let`, and its hover shows that `let`.
    let source = "pub trait Check = { let check: self => int }\n\
                  pub derive Check for record = {\n  \
                  /** The least the field may be. */\n  \
                  @attribute(Field)\n  let min: 'field => 'field = x => x\n  \
                  let check = _ => 0\n}\n\
                  pub derive Check for variant = {\n  let check = _ => 1\n}\n\
                  @deriving(Check)\ntype t = {@min(1) a: int, @Check.min(2) b: int}\n\
                  @deriving(Check)\ntype v = A | B\n";
    let file = SourceFile::new("test.hex", source);
    let analysis = analyze(file, &mut NoFiles);
    let slice = |offset: u32| {
        let def = definition(&analysis, offset).expect("a definition");
        let text = analysis
            .source(def.file)
            .unwrap()
            .slice(def.span)
            .to_string();
        (def.span.start, text)
    };
    let on_record = source.find("@deriving(Check)\ntype t").unwrap() as u32 + 11;
    let (_, head) = slice(on_record);
    assert_eq!(head, "derive Check for record");
    let on_variant = source.find("@deriving(Check)\ntype v").unwrap() as u32 + 11;
    let (_, head) = slice(on_variant);
    assert_eq!(head, "derive Check for variant");
    let shown = hover(&analysis, on_record).expect("a derive");
    assert_eq!(shown.text, "derive Check for record");
    let declared = source.find("let min").unwrap() as u32 + 4;
    let short = source.find("@min(1)").unwrap() as u32 + 2;
    assert_eq!(slice(short), (declared, "min".to_string()));
    let full = source.find("Check.min(2)").unwrap() as u32 + 7;
    assert_eq!(slice(full), (declared, "min".to_string()));
    let shown = hover(&analysis, short).expect("an attribute");
    assert_eq!(shown.text, "@attribute(Field)\nlet min: 'field => 'field");
    assert_eq!(
        shown.origin.as_deref(),
        Some("attribute `@Check.min` of `@deriving(Check)`")
    );
    assert_eq!(shown.doc.as_deref(), Some("The least the field may be."));
}
