//! Snapshot tests for diagnostic rendering.

use hex_syntax::{Diagnostic, SourceFile, Span};

/// The span of the `n`th (0-based) occurrence of `needle` in `file`.
fn find(file: &SourceFile, needle: &str, n: usize) -> Span {
    let (start, _) = file
        .text()
        .match_indices(needle)
        .nth(n)
        .unwrap_or_else(|| panic!("`{needle}` not found"));
    Span::new(start as u32, (start + needle.len()) as u32)
}

#[test]
fn error_with_label_and_help() {
    let file = SourceFile::new("main.hex", "let name = \"Hex\"\n\nConsole.log(nmae)\n");
    let diagnostic = Diagnostic::error("unknown name `nmae`", find(&file, "nmae", 0))
        .with_label("not found in this scope")
        .with_help("did you mean `name`?");
    insta::assert_snapshot!(diagnostic.render(&file));
}

#[test]
fn warning_without_label() {
    let file = SourceFile::new("main.hex", "let unused = 1\n");
    let diagnostic = Diagnostic::warning("unused variable `unused`", find(&file, "unused", 0));
    insta::assert_snapshot!(diagnostic.render(&file));
}

#[test]
fn secondary_label_on_same_line() {
    let file = SourceFile::new("main.hex", "let total = add(1, \"two\")\n");
    let diagnostic = Diagnostic::error("mismatched types", find(&file, "\"two\"", 0))
        .with_label("expected `int`, found `string`")
        .with_secondary(find(&file, "add", 0), "arguments of this function");
    insta::assert_snapshot!(diagnostic.render(&file));
}

#[test]
fn secondary_label_on_earlier_line() {
    let file = SourceFile::new(
        "shapes.hex",
        "let area = shape =>\n  switch shape {\n  | Circle(r) => r *. r\n  }\n",
    );
    let diagnostic = Diagnostic::error("this switch is not exhaustive", find(&file, "switch", 0))
        .with_label("`Square(_)` is not covered")
        .with_secondary(find(&file, "shape", 0), "`shape` has type `shape`")
        .with_help("add a case for `Square(_)`");
    insta::assert_snapshot!(diagnostic.render(&file));
}

#[test]
fn distant_lines_are_elided() {
    let mut text = String::from("let mut count = 0\n");
    for i in 0..10 {
        text.push_str(&format!("let x{i} = {i}\n"));
    }
    text.push_str("count = count + 1\n");
    let file = SourceFile::new("main.hex", text);
    let diagnostic = Diagnostic::error("cannot assign twice", find(&file, "count", 2))
        .with_label("assigned here")
        .with_secondary(find(&file, "count", 0), "declared here");
    insta::assert_snapshot!(diagnostic.render(&file));
}

#[test]
fn span_at_end_of_line_and_file() {
    let file = SourceFile::new("main.hex", "let x = (1 + 2\n");
    let eol = Diagnostic::error("expected `)`", Span::empty(14))
        .with_label("expected `)` here")
        .with_secondary(find(&file, "(", 0), "unclosed delimiter");
    let eof = Diagnostic::error("unexpected end of file", Span::empty(file.len()));
    insta::assert_snapshot!(format!("{}\n{}", eol.render(&file), eof.render(&file)));
}

#[test]
fn multi_line_span_marks_first_line() {
    let file = SourceFile::new("main.hex", "let s = \"abc\ndef\"\n");
    let diagnostic = Diagnostic::error("unterminated string", find(&file, "\"abc\ndef\"", 0))
        .with_label("this string");
    insta::assert_snapshot!(diagnostic.render(&file));
}

#[test]
fn tabs_and_unicode_keep_markers_aligned() {
    let file = SourceFile::new("main.hex", "\tlet s = \"héllo\" + x\n");
    let diagnostic = Diagnostic::error("unknown name `x`", find(&file, "x", 0))
        .with_label("not found in this scope");
    insta::assert_snapshot!(diagnostic.render(&file));
}

#[test]
fn wide_gutter_for_large_line_numbers() {
    let text = "let a = 1\n".repeat(99) + "let b = a +\n";
    let file = SourceFile::new("main.hex", text);
    let diagnostic = Diagnostic::error("expected an expression", find(&file, "+", 0))
        .with_label("after this operator");
    insta::assert_snapshot!(diagnostic.render(&file));
}

#[test]
fn labels_in_another_file() {
    let main = SourceFile::new("main.hex", "let p = Geometry.epsilon\n");
    let geometry = SourceFile::with_base(
        "geometry.hex",
        "pub let origin = 0.0\nlet epsilon = 1e-9\n",
        main.len() + 1,
    );
    let local = find(&geometry, "epsilon", 0);
    let def = Span::new(local.start + geometry.base(), local.end + geometry.base());
    let diagnostic = Diagnostic::error(
        "`epsilon` is private to `geometry.hex`",
        find(&main, "epsilon", 0),
    )
    .with_label("private")
    .with_secondary(def, "defined here without `pub`")
    .with_help("mark it `pub` to use it from other files");
    insta::assert_snapshot!(diagnostic.render_files(&[&main, &geometry]));
}

#[test]
fn spans_of_a_file_with_a_base() {
    let file = SourceFile::with_base("b.hex", "let x = 1\nlet y = x\n", 100);
    let parsed = hex_syntax::parse(&file);
    assert!(parsed.diagnostics.is_empty());
    let span = parsed.module.items[1].span;
    assert_eq!(span, Span::new(110, 119));
    assert_eq!(file.slice(span), "let y = x");
    assert_eq!(file.line_col(span.start).line, 2);
    let error = hex_syntax::parse(&SourceFile::with_base("c.hex", "let = 1\n", 100));
    let rendered = error.diagnostics[0].render(&SourceFile::with_base("c.hex", "let = 1\n", 100));
    assert!(rendered.contains("c.hex:1:5"), "{rendered}");
}
