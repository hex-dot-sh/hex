//! The lexer and parser never panic, and the lexer's output is always well
//! formed.

use std::path::Path;

use hex_syntax::{lex, parse, unquote, SourceFile, Span, TokenKind};

/// xorshift64*: a small, deterministic PRNG, so failures are reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Pieces that exercise every lexer mode and the boundaries between them.
const PIECES: &[&str] = &[
    "let",
    "x",
    "Some",
    "_",
    "'a",
    "'",
    "\"",
    "`",
    "${",
    "}",
    "{",
    "(",
    ")",
    "\\",
    "\\u{",
    "\\u{1F600}",
    "\\n",
    "/*",
    "*/",
    "//",
    "///",
    "/",
    "*",
    "0x",
    "0b",
    "0o",
    "1",
    "9",
    ".",
    "..",
    "...",
    "e",
    "e-",
    "_",
    "i8",
    "u",
    "f32",
    "->",
    "=>",
    "=",
    "|",
    "&",
    ";",
    "$",
    " ",
    "\t",
    "\n",
    "\r\n",
    "\r",
    "é",
    "😀",
    "\u{0}",
    "\u{feff}",
    "ü",
    "Ω",
];

fn random_input(rng: &mut Rng) -> String {
    let len = rng.below(40);
    let mut text = String::new();
    for _ in 0..len {
        if rng.below(8) == 0 {
            // Any Unicode scalar value at all.
            let c = loop {
                if let Some(c) = char::from_u32(rng.next() as u32 % 0x11_0000) {
                    break c;
                }
            };
            text.push(c);
        } else {
            text.push_str(PIECES[rng.below(PIECES.len())]);
        }
    }
    text
}

/// Lexes `text` and checks every property the parser and `hex fmt` rely on.
fn check(text: &str) {
    let file = SourceFile::new("fuzz.hex", text);
    let lexed = lex(&file);
    let len = file.len();
    let on_boundary = |offset: u32| text.is_char_boundary(offset as usize);

    let last = lexed.tokens.last().expect("at least the Eof token");
    assert_eq!(last.kind, TokenKind::Eof, "input {text:?}");
    assert_eq!(last.span, Span::empty(len), "input {text:?}");

    // Tokens and comments, in source order, never overlap.
    let mut spans: Vec<(Span, bool)> = lexed
        .tokens
        .iter()
        .map(|t| (t.span, t.kind == TokenKind::Eof))
        .chain(lexed.comments.iter().map(|c| (c.span, false)))
        .collect();
    spans.sort_by_key(|(span, _)| (span.start, span.end));
    let mut previous_end = 0;
    for (span, is_eof) in spans {
        assert!(
            span.start >= previous_end,
            "overlap at {span:?} in {text:?}"
        );
        assert!(span.end <= len, "{span:?} past the end of {text:?}");
        assert!(
            on_boundary(span.start) && on_boundary(span.end),
            "{span:?} in {text:?}"
        );
        assert!(
            is_eof || !span.is_empty(),
            "empty span {span:?} in {text:?}"
        );
        previous_end = span.end;
    }

    // Tokens come out in source order.
    for pair in lexed.tokens.windows(2) {
        assert!(pair[0].span.end <= pair[1].span.start, "input {text:?}");
    }

    for token in &lexed.tokens {
        if matches!(
            token.kind,
            TokenKind::Char
                | TokenKind::String
                | TokenKind::Template
                | TokenKind::TemplateHead
                | TokenKind::TemplateMiddle
                | TokenKind::TemplateTail
        ) {
            unquote(file.slice(token.span));
        }
    }

    for diagnostic in &lexed.diagnostics {
        let labels = std::iter::once(&diagnostic.primary).chain(&diagnostic.secondary);
        for label in labels {
            let span = label.span;
            assert!(span.end <= len && on_boundary(span.start) && on_boundary(span.end));
        }
        diagnostic.render(&file);
    }

    for diagnostic in parse(&file).diagnostics {
        diagnostic.render(&file);
    }
}

/// Set `HEX_FUZZ_ITERATIONS` to run more inputs, for example in release
/// mode before a lexer change lands.
#[test]
fn random_inputs_never_panic() {
    let iterations = std::env::var("HEX_FUZZ_ITERATIONS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(20_000);
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..iterations {
        let text = random_input(&mut rng);
        check(&text);
    }
}

#[test]
fn edge_inputs_never_panic() {
    let inputs = [
        "", "'", "''", "'\\", "'\\u{", "\"", "\"\\", "`", "`${", "`${`", "`${}", "}", "${", "/*",
        "/*/", "/**", "0x", "0b2", "1e", "1.", "1..", "\r", "\r\n", "\"\r\n", "`\r", "'é", "'é'",
        "😀", "\u{feff}", "é1", "1é", "0xé", "\\", "@'", "'_'", "'1",
    ];
    for text in inputs {
        check(text);
    }
}

#[test]
fn examples_lex_without_errors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut files = Vec::new();
    collect_hex_files(&root, &mut files);
    assert!(
        files.len() >= 5,
        "no examples found under {}",
        root.display()
    );
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        check(&text);
        let file = SourceFile::new(path.display().to_string(), text);
        let lexed = lex(&file);
        let errors: Vec<String> = lexed.diagnostics.iter().map(|d| d.render(&file)).collect();
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
}

fn collect_hex_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_hex_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "hex") {
            out.push(path);
        }
    }
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let shapes = [
        ("(", ")"),
        ("[", "]"),
        ("{", "}"),
        ("-", ""),
        ("!", ""),
        ("x => ", ""),
        ("f(", ")"),
        ("if x { ", " }"),
        ("{a: ", "}"),
    ];
    for (open, close) in shapes {
        let text = format!(
            "let a = {}1{}\n",
            open.repeat(100_000),
            close.repeat(100_000)
        );
        let file = SourceFile::new("deep.hex", text);
        let errors: Vec<_> = parse(&file)
            .diagnostics
            .into_iter()
            .filter(|d| d.message == "this is nested too deeply")
            .collect();
        assert_eq!(errors.len(), 1, "{open}");
    }
    let types = format!(
        "type t = {}int{}\n",
        "array<".repeat(100_000),
        ">".repeat(100_000)
    );
    let patterns = format!(
        "let f = ({}x{}) => 1\n",
        "Some(".repeat(100_000),
        ")".repeat(100_000)
    );
    for text in [types, patterns] {
        parse(&SourceFile::new("deep.hex", text));
    }
}

#[test]
fn moderate_nesting_parses() {
    let text = format!("let a = {}1{}\n", "(".repeat(200), ")".repeat(200));
    assert!(parse(&SourceFile::new("deep.hex", text))
        .diagnostics
        .is_empty());
}
