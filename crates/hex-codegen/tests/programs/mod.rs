//! The programs of the repository: its tests, examples, benchmarks and
//! docs, for what tries the compiler on many programs.

use std::fs;
use std::path::{Path, PathBuf};

/// Each program, or part of one, once.
pub fn programs(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    for folder in ["crates", "examples", "bench", "docs/spec", "lib"] {
        files_in(&root.join(folder), &mut files);
    }
    files.sort();
    let mut out = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).unwrap_or_default();
        match file.extension().and_then(|e| e.to_str()) {
            Some("rs") => out.extend(literals(&text)),
            Some("md") => out.extend(fenced(&text, "")),
            // The modules of the library are not programs; what their
            // comments show is.
            Some("hex") if file.starts_with(root.join("lib")) => {
                out.extend(fenced(&text, "* "));
            }
            _ => out.push(text),
        }
    }
    out.retain(|text| text.contains("let ") && text.len() < 20_000);
    out.sort();
    out.dedup();
    out
}

fn files_in(folder: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "target" && name != "src" {
                files_in(&path, out);
            }
            continue;
        }
        let in_tests = folder.ends_with("tests");
        if let Some("hex" | "md") = path.extension().and_then(|e| e.to_str()) {
            out.push(path);
        } else if in_tests && path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The contents of the string literals of a Rust file.
fn literals(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('"') {
        let (before, after) = (&rest[..at], &rest[at + 1..]);
        let hashes = before.len() - before.trim_end_matches('#').len();
        if hashes > 0 && before[..at - hashes].ends_with('r') {
            let end = format!("\"{}", "#".repeat(hashes));
            let Some(stop) = after.find(&end) else { break };
            out.push(after[..stop].to_string());
            rest = &after[stop + end.len()..];
        } else if before.ends_with('\'') || before.ends_with("'\\") {
            rest = after; // the character `'"'`
        } else {
            let (literal, left) = unescape(after);
            out.push(literal);
            rest = left;
        }
    }
    out
}

/// A string literal up to its quote, without its escapes; and the rest.
fn unescape(text: &str) -> (String, &str) {
    let mut out = String::new();
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return (out, &text[at + 1..]),
            '\\' => match chars.next() {
                Some((_, 'n')) => out.push('\n'),
                // The next line goes on, without its indentation.
                Some((at, '\n')) => {
                    let after = &text[at + 1..];
                    let skipped = after.len() - after.trim_start().len();
                    for _ in 0..after[..skipped].chars().count() {
                        chars.next();
                    }
                }
                Some((_, c)) => out.push(c),
                None => break,
            },
            c => out.push(c),
        }
    }
    (out, "")
}

/// The code blocks of a Markdown text, whose lines may start with
/// `before`, each as it is and as the body of a function.
fn fenced(text: &str, before: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut block: Option<String> = None;
    for line in text.lines() {
        let line = line.trim_start();
        let line = line.strip_prefix(before).unwrap_or(line);
        match &mut block {
            Some(code) if line.starts_with("```") => {
                out.push(format!("let example = () => {{\n{code}}}\n"));
                out.extend(block.take());
            }
            Some(code) => {
                code.push_str(line);
                code.push('\n');
            }
            None if line.starts_with("```hex") || line.starts_with("```rescript") => {
                block = Some(String::new());
            }
            None => {}
        }
    }
    out
}
