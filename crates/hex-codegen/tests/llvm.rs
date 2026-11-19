//! Tests for what the LLVM backend writes (T196), before LLVM optimizes
//! it. They run when the `llvm` feature is on, as it is for `hex`.
#![cfg(feature = "llvm")]

use hex_codegen::lower;
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, NoFiles};

fn ir(text: &str) -> String {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &res);
    let errors: Vec<_> = res.diagnostics.iter().chain(&checked.diagnostics).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let program = lower(&file, &parsed.module, &res, &checked).expect("lowers");
    hex_codegen::llvm::ir(&program, "main").expect("compiles")
}

/// The lines of `ir` after the first that starts with `from`, up to and
/// with the next that starts with `to`.
fn excerpt(ir: &str, from: &str, to: &str) -> String {
    let mut lines = ir.lines().skip_while(|line| !line.starts_with(from));
    assert!(lines.next().is_some(), "no line `{from}` in:\n{ir}");
    let mut out = Vec::new();
    for line in lines {
        out.push(line);
        if line.starts_with(to) {
            return plain(&out.join("\n"));
        }
    }
    panic!("no line `{to}` after `{from}` in:\n{ir}");
}

/// `text` with names that do not depend on what else the function holds:
/// values are numbered from 0 as they appear, as are the variables'
/// slots, and a block's name loses the number LLVM gave it and the list
/// of blocks that come before it.
fn plain(text: &str) -> String {
    let mut values: Vec<String> = Vec::new();
    let mut slots: Vec<String> = Vec::new();
    let number = |seen: &mut Vec<String>, name: &str| match seen.iter().position(|n| n == name) {
        Some(at) => at,
        None => {
            seen.push(name.to_string());
            seen.len() - 1
        }
    };
    let mut out = String::new();
    for line in text.lines() {
        let line = line.split("  ; preds").next().unwrap().trim_end();
        let line = match line.strip_suffix(':') {
            Some(label) => format!("{}:", label.trim_end_matches(|c: char| c.is_ascii_digit())),
            None => line.to_string(),
        };
        let mut rest = line.as_str();
        while let Some(at) = rest.find('%') {
            out.push_str(&rest[..=at]);
            rest = &rest[at + 1..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_'))
                .unwrap_or(rest.len());
            let name = &rest[..end];
            rest = &rest[end..];
            let digits = name.trim_start_matches('v');
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                if name.starts_with('v') {
                    out.push_str(&format!("v{}", number(&mut slots, name)));
                } else {
                    out.push_str(&number(&mut values, name).to_string());
                }
            } else {
                out.push_str(name.trim_end_matches(|c: char| c.is_ascii_digit()));
            }
        }
        out.push_str(rest);
        out.push('\n');
    }
    out
}

#[test]
fn counts_change_in_the_code_itself() {
    // `twice` holds its argument twice, and `main` lets go of the pair it
    // took apart: an `inc` and a `dec`, each written out with the runtime
    // called only for a shared object, the last reference, or while
    // `HEX_STATS` counts.
    let text = "type point = {x: int, y: int}\n\
                let twice = (p: point): (point, point) => (p, p)\n\
                let first = (pair: (point, point)): point => {\n  \
                let (a, _) = pair\n  a\n}\n\
                pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                let (a, b) = twice({x: 1, y: 2})\n  \
                Console.log(Int.toString(first((a, b)).x))\n  Ok()\n}\n";
    let ir = ir(text);
    // The second `inc` of the program and the `dec` after it: the first
    // `inc` ends where this begins.
    insta::assert_snapshot!("llvm_counts", excerpt(&ir, "inc.done:", "dec.done:"));
}
