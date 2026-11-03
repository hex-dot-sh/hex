//! Packages (`hex.toml`, D45, T57).
//!
//! A directory with `hex.toml` is a package: `hex build` and `hex dev`
//! with no file build `src/main.hex`, and modules are loaded from `src/`
//! because that file's directory is the module root (D14). The binary is
//! named after `[package].name`, so a package `todo-api` writes
//! `./todo-api` rather than `./main`. A file argument keeps the M1
//! behavior (D19) and does not read `hex.toml`.
//!
//! The reader is a small subset of TOML, enough for `[package]`: comments,
//! quoted strings and one field per line. `[dependencies]` and `[native]`
//! are rejected: packages cannot depend on other packages or on Rust code
//! until M4 (D54).

use std::path::{Path, PathBuf};

use hex_syntax::{Diagnostic, SourceFile, Span};

use crate::cli::{self, FAILED};

/// The language edition `hex.toml` may pin (reference §13).
const LANGUAGE: &str = "0.1";

/// A package whose manifest parsed and whose `src/main.hex` exists.
pub(crate) struct Package {
    /// `[package].name`, also the binary's file name.
    pub(crate) name: String,
    /// `src/main.hex`.
    pub(crate) main: PathBuf,
}

/// The package in `dir`, if `dir/hex.toml` exists.
///
/// `Ok(None)` means there is no manifest. A manifest that cannot be read
/// or that does not describe a program is printed and returned as `Err`.
pub(crate) fn load(dir: &Path) -> Result<Option<Package>, u8> {
    let path = dir.join("hex.toml");
    if !path.exists() {
        return Ok(None);
    }
    if !path.is_file() {
        eprintln!("hex: `{}` is not a file", path.display());
        return Err(FAILED);
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!(
                "hex: cannot read `{}`: {}",
                path.display(),
                cli::io_text(&e)
            );
            return Err(FAILED);
        }
    };
    let text = match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    };
    let file = SourceFile::new("hex.toml", text);
    let name = match parse(file.text()) {
        Ok(name) => name,
        Err(diagnostics) => return Err(show(&file, &diagnostics)),
    };
    let main = dir.join("src").join("main.hex");
    if !main.is_file() {
        eprintln!("hex: package `{name}` has no `src/main.hex`; add it, with `pub let main`");
        return Err(FAILED);
    }
    Ok(Some(Package { name, main }))
}

fn show(file: &SourceFile, diagnostics: &[Diagnostic]) -> u8 {
    for diagnostic in diagnostics {
        eprint!("{}", diagnostic.render(file));
        eprintln!();
    }
    let n = diagnostics.len();
    let plural = if n == 1 { "error" } else { "errors" };
    eprintln!("hex: could not read `hex.toml` ({n} {plural})");
    FAILED
}

fn parse(text: &str) -> Result<String, Vec<Diagnostic>> {
    let mut parser = Parser::new(text);
    while parser.i < parser.text.len() {
        parser.skip_ws_and_comments();
        if parser.i >= parser.text.len() {
            break;
        }
        let before = parser.i;
        if parser.peek() == Some('[') {
            parser.parse_section();
        } else if parser.section == Section::Skip {
            parser.skip_line();
        } else {
            parser.assignment();
        }
        if parser.i == before {
            parser.bump();
        }
    }
    parser.finish()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    None,
    Package,
    /// A section this compiler does not read. Its fields are skipped.
    Skip,
}

struct Parser<'a> {
    text: &'a str,
    i: usize,
    diagnostics: Vec<Diagnostic>,
    section: Section,
    package_header: Option<Span>,
    saw_name: bool,
    saw_version: bool,
    saw_hex: bool,
    name: Option<String>,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Parser<'a> {
        Parser {
            text,
            i: 0,
            diagnostics: Vec::new(),
            section: Section::None,
            package_header: None,
            saw_name: false,
            saw_version: false,
            saw_hex: false,
            name: None,
        }
    }

    fn finish(mut self) -> Result<String, Vec<Diagnostic>> {
        self.require();
        self.diagnostics.sort_by_key(|d| d.primary.span.start);
        if self.diagnostics.is_empty() {
            Ok(self
                .name
                .expect("package name is set when hex.toml has no errors"))
        } else {
            Err(self.diagnostics)
        }
    }

    fn require(&mut self) {
        let Some(header) = self.package_header else {
            self.error(
                "hex.toml has no `[package]` section",
                Span::empty(0),
                "start the file with `[package]`, then `name`, `version` and `hex`",
            );
            return;
        };
        let mut missing = Vec::new();
        if !self.saw_name {
            missing.push("name");
        }
        if !self.saw_version {
            missing.push("version");
        }
        if !self.saw_hex {
            missing.push("hex");
        }
        if missing.is_empty() {
            return;
        }
        self.error(
            format!("package is missing {}", join_fields(&missing)),
            header,
            format!("add {}", join_examples(&missing)),
        );
    }

    fn parse_section(&mut self) {
        let start = self.i;
        if self.text[self.i..].starts_with("[[") {
            self.skip_line();
            self.error(
                "hex.toml has no arrays of tables",
                self.span_at(start),
                "write `[package]`",
            );
            self.section = Section::Skip;
            return;
        }
        self.bump();
        self.skip_horiz();
        let name_start = self.i;
        while self.peek().is_some_and(|c| c != ']' && c != '\n') {
            self.bump();
        }
        let name = self.text[name_start..self.i].trim().to_string();
        if !self.eat(']') {
            self.error("unclosed section", self.span_at(start), "close it with `]`");
            self.skip_line();
            self.section = Section::Skip;
            return;
        }
        let span = self.span_at(start);
        self.skip_horiz();
        if self.peek().is_some_and(|c| c != '\n' && c != '#') {
            let extra = self.i;
            self.skip_line();
            self.error(
                "unexpected text after the section",
                self.span_at(extra),
                "put the section on its own line",
            );
        }
        self.open_section(&name, span);
    }

    fn open_section(&mut self, name: &str, span: Span) {
        if name == "package" {
            if self.package_header.is_some() {
                self.error(
                    "duplicate section `[package]`",
                    span,
                    "keep a single `[package]` section",
                );
                self.section = Section::Skip;
            } else {
                self.package_header = Some(span);
                self.section = Section::Package;
            }
            return;
        }
        if name == "dependencies" || name.starts_with("dependencies.") {
            self.error(
                "dependencies are planned for M4",
                span,
                "remove this section; a package cannot depend on others yet",
            );
            self.section = Section::Skip;
            return;
        }
        // Reference §13: Rust code behind `#[hex::export]` (D54).
        if name == "native" || name.starts_with("native.") {
            self.error(
                "native code from Rust is planned for M4",
                span,
                "remove this section; Hex code cannot call Rust yet",
            );
            self.section = Section::Skip;
            return;
        }
        if name.is_empty() {
            self.error("expected a section name", span, "write `[package]`");
        } else {
            self.error(
                format!("unknown section `[{name}]`"),
                span,
                "remove it; `hex.toml` only needs `[package]`",
            );
        }
        self.section = Section::Skip;
    }

    fn assignment(&mut self) {
        let start = self.i;
        let Some(key) = self.parse_key() else {
            return;
        };
        let key_span = self.span_at(start);
        self.skip_horiz();
        if !self.eat('=') {
            self.error(
                format!("expected `=` after `{key}`"),
                Span::empty(self.i as u32),
                "write the field as `name = \"myapp\"`",
            );
            self.skip_line();
            return;
        }
        self.skip_horiz();
        let value = self.string_value();
        self.skip_horiz();
        if self.peek().is_some_and(|c| c != '\n' && c != '#') {
            let extra = self.i;
            self.skip_line();
            self.error(
                "unexpected text after the value",
                self.span_at(extra),
                "keep one field on the line",
            );
        }
        self.set_field(&key, key_span, value);
    }

    fn parse_key(&mut self) -> Option<String> {
        if self.peek() == Some('"') {
            return self.string_value().map(|(text, _)| text);
        }
        let start = self.i;
        if !self.peek().is_some_and(is_key_char) {
            self.error(
                "expected a field or a section",
                Span::empty(self.i as u32),
                "write `[package]`, or a field such as `name = \"myapp\"`",
            );
            self.skip_line();
            return None;
        }
        while self.peek().is_some_and(is_key_char) {
            self.bump();
        }
        Some(self.text[start..self.i].to_string())
    }

    /// A double-quoted string. On failure the bad text is consumed and the
    /// error is already recorded.
    fn string_value(&mut self) -> Option<(String, Span)> {
        let start = self.i;
        if !self.eat('"') {
            if self.peek().is_some_and(|c| c != '\n' && c != '#') {
                while self.peek().is_some_and(|c| !c.is_whitespace() && c != '#') {
                    self.bump();
                }
            }
            let span = if self.i == start {
                Span::empty(start as u32)
            } else {
                self.span_at(start)
            };
            self.error(
                "expected a string",
                span,
                "write the value in double quotes, as in `\"0.1.0\"`",
            );
            return None;
        }
        let mut value = String::new();
        let mut ok = true;
        loop {
            let Some(c) = self.peek() else {
                self.error("unclosed string", self.span_at(start), "close it with `\"`");
                return None;
            };
            if c == '\n' {
                self.error(
                    "unclosed string",
                    self.span_at(start),
                    "strings in hex.toml stay on one line; close it with `\"`",
                );
                return None;
            }
            self.bump();
            match c {
                '"' => {
                    return if ok {
                        Some((value, self.span_at(start)))
                    } else {
                        None
                    };
                }
                '\\' => match self.peek() {
                    Some('\\') => {
                        self.bump();
                        value.push('\\');
                    }
                    Some('"') => {
                        self.bump();
                        value.push('"');
                    }
                    Some('n') => {
                        self.bump();
                        value.push('\n');
                    }
                    Some('t') => {
                        self.bump();
                        value.push('\t');
                    }
                    Some('r') => {
                        self.bump();
                        value.push('\r');
                    }
                    Some(_) => {
                        let esc = self.i - 1;
                        self.bump();
                        ok = false;
                        self.error(
                            "unknown escape in this string",
                            self.span_at(esc),
                            r#"the escapes are `\\`, `\"`, `\n`, `\t` and `\r`"#,
                        );
                    }
                    None => {
                        self.error("unclosed string", self.span_at(start), "close it with `\"`");
                        return None;
                    }
                },
                other => value.push(other),
            }
        }
    }

    fn set_field(&mut self, key: &str, key_span: Span, value: Option<(String, Span)>) {
        if self.section != Section::Package {
            self.error(
                format!("expected `[package]` before `{key}`"),
                key_span,
                "start the file with `[package]`",
            );
            return;
        }
        if !matches!(key, "name" | "version" | "hex") {
            self.error(
                format!("unknown package field `{key}`"),
                key_span,
                "`[package]` has `name`, `version` and `hex`",
            );
            return;
        }
        let seen = match key {
            "name" => self.saw_name,
            "version" => self.saw_version,
            _ => self.saw_hex,
        };
        if seen {
            self.error(
                format!("package field `{key}` is set twice"),
                key_span,
                "remove this line",
            );
            return;
        }
        match key {
            "name" => self.saw_name = true,
            "version" => self.saw_version = true,
            _ => self.saw_hex = true,
        }
        let Some((text, span)) = value else {
            return;
        };
        match key {
            "name" => self.set_name(text, span),
            "version" if text.is_empty() => {
                self.error(
                    "version must not be empty",
                    span,
                    "write `version = \"0.1.0\"`",
                );
            }
            "version" => {}
            _ if text.is_empty() => {
                self.error(
                    "hex version must not be empty",
                    span,
                    format!("this compiler supports `hex = \"{LANGUAGE}\"`"),
                );
            }
            _ if text != LANGUAGE => {
                self.error(
                    format!("unknown Hex language version `{text}`"),
                    span,
                    format!("this compiler supports `hex = \"{LANGUAGE}\"`"),
                );
            }
            _ => {}
        }
    }

    fn set_name(&mut self, text: String, span: Span) {
        if text.is_empty() {
            self.error(
                "package name must not be empty",
                span,
                "write `name = \"myapp\"`",
            );
            return;
        }
        if !is_binary_name(&text) {
            self.error(
                format!("`{text}` is not a valid package name"),
                span,
                "the name is the binary's file name: letters, digits, '-' and '_', \
                 starting with a letter or digit, as in \"todo-api\"",
            );
            return;
        }
        self.name = Some(text);
    }

    fn error(&mut self, message: impl Into<String>, span: Span, help: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(message, span).with_help(help));
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r' | '\n') => {
                    self.bump();
                }
                Some('#') => self.skip_line(),
                _ => break,
            }
        }
    }

    fn skip_horiz(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\r')) {
            self.bump();
        }
    }

    fn skip_line(&mut self) {
        while self.peek().is_some_and(|c| c != '\n') {
            self.bump();
        }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.i..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, want: char) -> bool {
        if self.peek() == Some(want) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn span_at(&self, start: usize) -> Span {
        Span::new(start as u32, self.i as u32)
    }
}

fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// A single path component that can be the binary's file name.
fn is_binary_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphanumeric() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn join_fields(fields: &[&str]) -> String {
    join(
        &fields
            .iter()
            .map(|field| format!("`{field}`"))
            .collect::<Vec<_>>(),
    )
}

fn join_examples(fields: &[&str]) -> String {
    join(
        &fields
            .iter()
            .map(|field| format!("`{}`", example(field)))
            .collect::<Vec<_>>(),
    )
}

fn example(field: &str) -> &'static str {
    match field {
        "name" => "name = \"myapp\"",
        "version" => "version = \"0.1.0\"",
        _ => "hex = \"0.1\"",
    }
}

fn join(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [left, right] => format!("{left} and {right}"),
        many => {
            let (last, rest) = many.split_last().unwrap();
            format!("{} and {last}", rest.join(", "))
        }
    }
}
