//! Tests for what the LLVM backend writes (T196), before LLVM optimizes
//! it. They run when the `llvm` feature is on, as it is for `hex`.
#![cfg(feature = "llvm")]

use hex_codegen::target::Target;
use hex_codegen::{lower, lower_release_for};
use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve_program, NoFiles};

fn program(text: &str) -> hex_codegen::ir::Program {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let errors: Vec<_> = res.diagnostics.iter().chain(&checked.diagnostics).collect();
    assert!(errors.is_empty(), "{errors:?}");
    lower(&file, &parsed.module, &res, &checked).expect("lowers")
}

fn ir(text: &str) -> String {
    hex_codegen::llvm::ir(&program(text), "main").expect("compiles")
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
    // `twice` holds its argument twice, and lets go of it when the task
    // stops at its budget check: a `dec` and an `inc`, each written out
    // with the runtime called only for a shared object, the last
    // reference, or while `HEX_STATS` counts. The pair goes to `first`
    // whole, so `twice` still makes it (D309).
    let text = "type point = {x: int, y: int}\n\
                let twice = (p: point): (point, point) => (p, p)\n\
                let first = (pair: (point, point)): point => {\n  \
                let (a, _) = pair\n  a\n}\n\
                pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                let pair = twice({x: 1, y: 2})\n  \
                Console.log(Int.toString(first(pair).x))\n  Ok()\n}\n";
    let ir = ir(text);
    let twice = (ir.split("\ndefine "))
        .find(|f| f.lines().next().is_some_and(|l| l.contains("_Main_twice(")))
        .expect("twice");
    insta::assert_snapshot!("llvm_counts", excerpt(twice, "next:", "inc.done:"));
}

#[test]
fn a_tail_call_that_returns_parts_compiles() {
    // T249 (D309): `around (parts)` ends in a `musttail` call to `clip
    // (parts)` that returns the tag and the fields. LLVM 19's dead
    // argument pass drops a part that no caller of a function reads from
    // what the function returns even when it ends in such a call, and
    // the call then no longer matches, which LLVM cannot compile (the
    // release build of `site/web` did, in `Date.utc`: `docs_site_builds`).
    // A function with parts and a tail call is listed in
    // `llvm.compiler.used`, so the pass leaves it as it is.
    let text = "type two = A(int) | B(string)\n\
                let rec clip = (n: int): two =>\n  \
                if n > 100 { clip(n - 100) } else if n % 2 == 0 { A(n) } else { B(\"odd\") }\n\
                let rec around = (n: int, k: int): two =>\n  \
                if k == 0 { clip(n) } else { around(n + 1, k - 1) }\n\
                pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                let n = Array.length(args)\n  \
                let a = switch around(n, 3) { | A(_) => 1 | B(_) => 2 }\n  \
                let b = switch clip(n * 7) { | A(x) => x | B(t) => String.length(t) }\n  \
                Console.log(Int.toString(a + b))\n  Ok()\n}\n";
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let program =
        hex_codegen::lower_release(&file, &parsed.module, &res, &checked).expect("lowers");
    assert!(program
        .functions
        .iter()
        .any(|f| f.name == "Main.around (parts)"));
    let ir = hex_codegen::llvm::ir(&program, "main").expect("compiles");
    assert!(ir.contains("@llvm.compiler.used"), "{ir}");
    hex_codegen::llvm::object(&program, "main").expect("LLVM compiles it");
}

#[test]
fn a_loop_over_numbers_becomes_vector_code() {
    // A `for` loop runs in chunks, and the loop over one chunk's rounds
    // writes no budget and calls nothing (T197): LLVM adds the elements
    // several at a time. `+%` wraps; `+` panics on overflow, a way out of
    // the loop in every round, which LLVM does not make vector code of.
    let text = "let rec fill = (a: array<int>, n: int): array<int> =>\n  \
                if n == 0 { a } else { fill(a->Array.concat([n]), n - 1) }\n\
                pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                let a = fill([], 3000)\n  let mut total = 0\n  \
                for x in a { total = total +% x }\n  \
                Console.log(Int.toString(total))\n  Ok()\n}\n";
    let optimized = hex_codegen::llvm::optimized_ir(&program(text), "main").expect("compiles");
    assert!(
        optimized.contains("x i64>"),
        "no vector of integers in:\n{optimized}"
    );
    // The same loop with `+` stays one element at a time.
    let checked = text.replace("+%", "+");
    let optimized = hex_codegen::llvm::optimized_ir(&program(&checked), "main").expect("compiles");
    assert!(!optimized.contains("x i64>"), "{optimized}");
}

#[test]
fn a_small_function_that_calls_nothing_starts_without_a_stack_check() {
    // T197: `step` calls no function, so it is never part of a recursion,
    // and its frame is small: the room its caller's check found holds it.
    // `count` calls itself, and checks as it starts.
    let text = "let step = (state: int): int => (state *% 48271) % 2147483647\n\
                let rec count = (n: int, state: int): int =>\n  \
                if n == 0 { state } else { count(n - 1, step(state)) }\n\
                pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                Console.log(Int.toString(count(1000, 7)))\n  Ok()\n}\n";
    let program = program(text);
    let checks = |name: &str| {
        program
            .functions
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no function `{name}`"))
            .checks_stack()
    };
    assert!(!checks("Main.step"));
    assert!(checks("Main.count"));
    assert!(checks("Main.main"));
    let ir = hex_codegen::llvm::ir(&program, "main").expect("compiles");
    let overflow = |name: &str| body(&ir, name).contains("@hex_stack_overflow");
    assert!(!overflow("Main_step"), "{ir}");
    assert!(overflow("Main_count"), "{ir}");
}

/// The body of the function whose name ends with `name`: what is between
/// its braces.
fn body(ir: &str, name: &str) -> String {
    let mut lines = ir.lines();
    let found = lines
        .by_ref()
        .any(|line| line.starts_with("define ") && line.contains(&format!("{name}(")));
    assert!(found, "no function `{name}` in:\n{ir}");
    lines
        .take_while(|line| *line != "}")
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn objects_lengths_and_the_runtime_are_described_to_llvm() {
    // T198: what LLVM cannot find out by itself. An object a Hex function
    // takes or gives is one; a length and a tag are not negative; an
    // element's address never wraps; the runtime's functions never
    // unwind, but for `hex_raise`; `hex_alloc_heap_fields` gives new memory.
    let text = "type shape = Circle(int) | Square(int)\n\
                let side = (s: shape): int =>\n  switch s {\n  | Circle(r) => r\n  | Square(a) => a\n  }\n\
                let pick = (items: array<string>, shapes: array<shape>): string =>\n  \
                if Array.length(items) > side(shapes->Array.unsafeGet(0)) { items->Array.unsafeGet(1) } else { \"none\" }\n\
                pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                Console.log(pick(args, [Circle(1), Square(2)]))\n  Ok()\n}\n";
    let ir = ir(text);
    let mut lines: Vec<String> = Vec::new();
    for line in ir.lines() {
        let line = line.trim();
        let wanted = (line.starts_with("define") && line.contains("Main_pick"))
            || (line.starts_with("declare") && line.contains("@hex_alloc_heap_fields"))
            || line.starts_with("declare void @hex_raise")
            || line.starts_with("declare void @hex_console_log_string")
            || line.contains("!range")
            || line.contains("mul nuw nsw")
            || line.contains("getelementptr inbounds")
            || line.starts_with("attributes #")
            || (line.starts_with('!') && line.contains("i64 0") | line.contains("i32 0"));
        if wanted {
            // The section's name is the platform's.
            let line = plain(line.split(" section ").next().unwrap());
            // Nor does the function's number matter.
            let line = match line.split_once("@hx") {
                Some((before, after)) => {
                    format!(
                        "{before}@hx{}",
                        after.trim_start_matches(|c: char| c.is_ascii_digit())
                    )
                }
                None => line,
            };
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    insta::assert_snapshot!("llvm_described", lines.concat());
}

#[test]
fn a_tail_call_that_returns_many_parts_compiles_for_every_target() {
    // D376: x86-64 returns values in three registers for integers and
    // addresses. A `musttail` call that returns more of them was an error of
    // LLVM there, and not on arm64, so the host's own object is not enough.
    let text = include_str!("../../hex-cli/tests/many_parts.hex");
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    for target in Target::ALL {
        let goal = Target::parse(target).expect(target);
        let program =
            lower_release_for(&file, &parsed.module, &res, &checked, goal.width()).expect("lowers");
        hex_codegen::llvm::object_for(&program, "main", goal)
            .unwrap_or_else(|e| panic!("{target}: {e}"));
    }
}

#[test]
fn tables_of_strings_hold_addresses_of_either_width() {
    // A string of four letters fits in an address of 64 bits and not in
    // one of 32, where the table points to its object instead (D131).
    let items: Vec<String> = (0..65)
        .map(|i| ["\"abc\"", "\"abcd\"", "\"a longer word\""][i % 3].to_string())
        .collect();
    let text = format!(
        "let words = () => [{}]\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
         Console.log(words()->Array.join(\",\"))\n  Ok()\n}}\n",
        items.join(", ")
    );
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    for (goal, values, objects) in [(Target::browser(), 22, 43), (Target::host(), 44, 21)] {
        let program =
            lower_release_for(&file, &parsed.module, &res, &checked, goal.width()).unwrap();
        let ir = hex_codegen::llvm::ir_for(&program, "main", goal).expect("compiles");
        let table = (ir.lines())
            .find(|line| line.starts_with("@hx_table") && line.contains("[65 x ptr]"))
            .unwrap_or_else(|| panic!("no table in:\n{ir}"));
        assert_eq!(
            table.matches("ptr inttoptr (i64 ").count(),
            values,
            "{table}"
        );
        assert_eq!(table.matches("ptr @").count(), objects, "{table}");
    }
}

#[test]
fn a_128_bit_integer_in_an_object_is_aligned_to_8_bytes() {
    // Objects are aligned to 8 bytes. With the 16 that LLVM takes for an
    // `i128`, x86-64 loads and stores it with `movaps`, which crashes at
    // any other address; emulators do not.
    let text = "type account = {name: string, mut total: i128}\n\
                let add = (a: account, more: array<i128>): (account, array<i128>) => {\n  \
                let mut a = a\n  let mut more = more\n  \
                a.total = a.total + more->Array.unsafeGet(0)\n  \
                more[1] = a.total\n  (a, more)\n}\n\
                pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
                let n = if args->Array.length > 1 { 1i128 } else { 5i128 }\n  \
                let (a, more) = add({name: \"a\", total: n}, [n, 2i128])\n  \
                Console.log(a.total)\n  Console.log(more->Array.unsafeGet(1))\n  Ok()\n}\n";
    let ir = ir(text);
    let (mut loads, mut stores) = (0, 0);
    for line in ir.lines().map(str::trim) {
        // The slots of variables (`%v`) are LLVM's own, and aligned to 16.
        let load = line.contains("= load i128, ptr ");
        let store = line.starts_with("store i128 ");
        if !(load || store) || line.contains("ptr %v") {
            continue;
        }
        assert!(line.ends_with("align 8"), "{line}");
        loads += usize::from(load);
        stores += usize::from(store);
    }
    assert!(loads >= 2 && stores >= 2, "{loads} loads, {stores} stores");
}

#[test]
fn a_tail_call_of_a_function_that_takes_more_compiles_for_windows() {
    // Four parameters go in registers there and the others on the stack,
    // where LLVM cannot make more room for a tail call (D461). LLVM would
    // end this process if it had to. The calls are of functions, and of
    // closures, and LLVM does not put one function into the other.
    let text = r#"
type rec step = {next: (step, int) => int, name: string}
let rec few = (n: int, seen: array<string>): int => {
  let name = `${n}`
  if String.length(name) > 100 { Console.log(name) }
  if n == 0 { Array.length(seen) } else { many(n, name, name, n + 1, n * 2, seen, 0.5) }
}
and many = (n: int, a: string, b: string, c: int, d: int, seen: array<string>, x: float): int => {
  let all = `${a}${b}${c}${d}`
  if String.includes(all, "x") { Console.log(all) }
  if n % 7 == 6 && x < 0.7 { many(n - 1, b, a, d, c, seen, 0.9) } else { few(n - 1, seen) }
}
let rec wide = (step: step, n: int, a: float, b: string, c: int, d: array<int>): int => {
  let text = `${b} ${n}`
  if String.includes(text, "x") { Console.log(text) }
  if n <= 0 { c + Array.length(d) } else { step.next(step, n - 1) }
}
pub let main = (_args: array<string>): result<unit, string> => {
  let next = (step: step, n) => {
    let name = `${step.name}${n}`
    if String.includes(name, "x") { Console.log(name) }
    wide(step, n, 0.5, name, 2, [1, 2, 3])
  }
  let step = {next, name: "four"}
  Console.log(few(100, []) + step.next(step, 100))
  Ok()
}
"#;
    let target = hex_codegen::target::Target::parse("x86_64-windows").unwrap();
    let object = hex_codegen::llvm::object_for(&program(text), "main", target);
    assert!(object.is_ok_and(|object| !object.is_empty()));
}
