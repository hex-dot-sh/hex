//! Correct programs changed at random, for `scripts/fuzz/fuzz.py`.
//!
//! ```text
//! mutants <repository> <folder> <seed>
//! mutants kept <file>
//! mutants all <repository>
//! ```
//!
//! Takes programs out of the repository (its tests, examples, benchmarks
//! and docs), and changes each a few times: an expression in place of
//! another, an annotation left out, a part of a statement given a name
//! first. Most changes give an error. Where the type checker has none, the
//! second one (`hex_types::recheck`) and the lowering to code must have
//! none either, and nothing may panic.
//!
//! What fails is written to `<folder>`, and the exit code is 1. A seed
//! gives the same programs at the same commit. The last lines name the
//! files `run-<n>.hex`: changed programs that were accepted and that use
//! nothing outside themselves, which `fuzz.py` builds and runs.
//!
//! The second form lowers a program whose errors are all of closures that
//! change a `let mut` and are kept, as if the type checker had missed them,
//! and prints the line of each variable that `hex_codegen::spot` reports.
//! The third tries every program of the repository as it is.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hex_codegen::lower;
use hex_syntax::ast::*;
use hex_syntax::{parse, Severity, SourceFile, Span};
use hex_types::{check, check_main, resolve_program, NoFiles};

/// How many programs a seed takes, and how many times each is changed.
const PROGRAMS: usize = 5;
const CHANGED: usize = 16;

/// How many accepted programs a seed gives to run.
const RUN: usize = 3;

/// Modules through which a program reaches what is outside it, or that
/// give something else at each run. A program that names one is checked
/// but not run.
const OUTSIDE: &[&str] = &[
    "Bench", "Crypto", "Date", "Dgram", "Dns", "Env", "File", "Fs", "Http", "Log", "Net",
    "PageTest", "Postgres", "Process", "Query", "Sqlite", "Task", "Time", "Tls",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, file] = args.as_slice() {
        match mode.as_str() {
            "kept" => return kept(Path::new(file)),
            "all" => return all(Path::new(file)),
            _ => {}
        }
    }
    let [root, folder, seed] = args.as_slice() else {
        eprintln!("usage: mutants <repository> <folder> <seed>");
        return ExitCode::from(2);
    };
    let (root, folder) = (PathBuf::from(root), PathBuf::from(folder));
    let seed: u64 = seed.parse().expect("the seed is a number");
    // Deep programs need more than the stack of a main thread.
    let run = std::thread::Builder::new().stack_size(256 << 20);
    let thread = run.spawn(move || mutants(&root, &folder, seed));
    match thread.expect("a thread starts").join() {
        Ok(true) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// Tries every program of the repository, a few at a time.
fn all(root: &Path) -> ExitCode {
    let programs = programs(root);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let accepted = std::sync::atomic::AtomicUsize::new(0);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..3 {
            let work = || loop {
                let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(text) = programs.get(n) else { break };
                let verdict = catch_unwind(|| verdict(text))
                    .unwrap_or_else(|_| Verdict::Wrong("the compiler panicked".to_string()));
                match verdict {
                    Verdict::Refused => {}
                    Verdict::Accepted => {
                        accepted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    Verdict::Wrong(message) => wrong.lock().unwrap().push((message, text)),
                }
            };
            let thread = std::thread::Builder::new().stack_size(256 << 20);
            thread.spawn_scoped(scope, work).expect("a thread starts");
        }
    });
    let wrong = wrong.into_inner().unwrap();
    for (message, text) in &wrong {
        eprintln!("{message}\n{text}\n");
    }
    let accepted = accepted.into_inner();
    let (all, wrong) = (programs.len(), wrong.len());
    println!("{all} programs, {accepted} accepted, {wrong} wrong");
    ExitCode::from(u8::from(wrong > 0))
}

/// Prints the line of each `let mut` that the second look finds changed by a
/// closure that is kept, though the type checker refused the program.
fn kept(path: &Path) -> ExitCode {
    let text = fs::read_to_string(path).expect("the file can be read");
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let mut errors = parsed.diagnostics.iter().chain(&res.diagnostics);
    if let Some(error) = errors.next() {
        eprintln!("not a program: {}", error.render(&file));
        return ExitCode::FAILURE;
    }
    for error in lower(&file, &parsed.module, &res, &checked)
        .err()
        .unwrap_or_default()
    {
        if !error.message.starts_with("internal error: a closure") {
            eprintln!("{}", error.render(&file));
            return ExitCode::FAILURE;
        }
        println!("{}", file.line_col(error.primary.span.start).line);
    }
    ExitCode::SUCCESS
}

/// Tries the programs of `seed`; whether none failed.
fn mutants(root: &Path, folder: &Path, seed: u64) -> bool {
    let programs = programs(root);
    let mut random = Random::new(seed);
    thread_local!(static AT: RefCell<String> = const { RefCell::new(String::new()) });
    std::panic::set_hook(Box::new(|info| {
        AT.with(|at| *at.borrow_mut() = info.to_string());
    }));
    // The one at hand is on disk, for when the process itself ends.
    let trying = folder.join("trying.hex");
    let try_ = |text: &str| {
        fs::write(&trying, text).expect("the folder can be written");
        catch_unwind(AssertUnwindSafe(|| verdict(text))).unwrap_or_else(|_| {
            Verdict::Wrong(AT.with(|at| format!("the compiler panicked: {}", at.borrow())))
        })
    };
    // Each problem once, with the shortest program that has it.
    let mut wrong: BTreeMap<String, String> = BTreeMap::new();
    let (mut taken, mut accepted) = (0, Vec::new());
    while taken < PROGRAMS {
        let original = random.pick(&programs);
        match try_(original) {
            Verdict::Refused => continue,
            Verdict::Accepted => {}
            Verdict::Wrong(message) => {
                wrong.insert(message, original.clone());
            }
        }
        taken += 1;
        for _ in 0..CHANGED {
            let mut text = original.clone();
            for _ in 0..1 + random.below(3) {
                if let Some(changed) = change(&text, &mut random) {
                    text = changed;
                }
            }
            match try_(&text) {
                _ if text == *original => {}
                Verdict::Refused => {}
                Verdict::Accepted => accepted.push(text),
                Verdict::Wrong(message) => {
                    let shortest = wrong.entry(message).or_insert_with(|| text.clone());
                    if text.len() < shortest.len() {
                        *shortest = text;
                    }
                }
            }
        }
    }
    fs::remove_file(&trying).expect("it was written");
    accepted.retain(|text| runs_alone(text));
    for i in 0..RUN.min(accepted.len()) {
        let text = accepted.swap_remove(random.below(accepted.len()));
        let name = format!("run-{i}.hex");
        fs::write(folder.join(&name), text).expect("the folder can be written");
        println!("{name}");
    }
    for (i, (message, text)) in wrong.iter().enumerate() {
        let name = format!("program-{i}.hex");
        fs::write(folder.join(&name), text).expect("the folder can be written");
        eprintln!("{name}: {message}");
    }
    wrong.is_empty()
}

/// Whether `text` is a program with a `main`, and names no module that
/// reaches outside. Nor one that writes to stderr, where a leak is told.
fn runs_alone(text: &str) -> bool {
    text.contains("pub let main")
        && !text.contains("Console.error")
        && OUTSIDE.iter().all(|module| {
            !(text.match_indices(module)).any(|(at, _)| {
                let name = |c: char| c.is_alphanumeric() || c == '_';
                !text[..at].ends_with(name) && !text[at + module.len()..].starts_with(name)
            })
        })
}

enum Verdict {
    /// It has errors, as a program may.
    Refused,
    Accepted,
    /// The compiler does not agree with itself.
    Wrong(String),
}

fn verdict(text: &str) -> Verdict {
    // Only `hex build` has the files a program reads as it is built.
    if text.contains("Fs.embed") {
        return Verdict::Refused;
    }
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    if !parsed.diagnostics.is_empty() {
        return Verdict::Refused;
    }
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let mut errors = (res.diagnostics.iter().chain(&checked.diagnostics))
        .filter(|d| d.severity == Severity::Error)
        .peekable();
    if errors.peek().is_some() {
        return match errors.find(|d| d.message.starts_with("internal error")) {
            Some(d) => Verdict::Wrong(format!("{}: {}", d.message, d.primary.message)),
            None => Verdict::Refused,
        };
    }
    if !text.contains("pub let main") {
        return Verdict::Accepted;
    }
    if !check_main(&parsed.module, &res, &checked).is_empty() {
        return Verdict::Refused;
    }
    match lower(&file, &parsed.module, &res, &checked) {
        Ok(_) => Verdict::Accepted,
        Err(errors) => Verdict::Wrong(format!(
            "accepted, but not lowered: {}: {}",
            errors[0].message, errors[0].primary.message
        )),
    }
}

// The programs of the repository.

fn programs(root: &Path) -> Vec<String> {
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

// Changes.

/// A small generator of random numbers (xorshift).
struct Random(u64);

impl Random {
    fn new(seed: u64) -> Random {
        Random(0x9E37_79B9_7F4A_7C15 ^ (seed + 1).wrapping_mul(0xD1B5_4A32_D192_ED03))
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n
    }

    fn pick<'t, T>(&mut self, items: &'t [T]) -> &'t T {
        &items[self.below(items.len())]
    }
}

/// `text` changed in one place; `None` when there is no such place.
fn change(text: &str, random: &mut Random) -> Option<String> {
    let parsed = parse(&SourceFile::new("main.hex", text));
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let mut parts = Parts::default();
    parts.items(&parsed.module.items);
    match random.below(12) {
        0..=2 if !parts.exprs.is_empty() => {
            let (place, other) = (*random.pick(&parts.exprs), *random.pick(&parts.exprs));
            let other = cut(text, other);
            (other.len() <= 300).then(|| put(text, place, other))
        }
        3 | 4 if !parts.annotations.is_empty() => {
            Some(put(text, *random.pick(&parts.annotations), ""))
        }
        5 if !parts.types.is_empty() => {
            let (place, other) = (*random.pick(&parts.types), *random.pick(&parts.types));
            Some(put(text, place, cut(text, other)))
        }
        6..=9 if !parts.stmts.is_empty() => {
            let (stmt, inside) = random.pick(&parts.stmts);
            (!inside.is_empty()).then(|| name_first(text, *stmt, *random.pick(inside), random))
        }
        10 if !parts.stmts.is_empty() => {
            // The same statement twice, or another one in its place.
            let (place, _) = random.pick(&parts.stmts);
            let (other, _) = random.pick(&parts.stmts);
            let other = cut(text, *other);
            (other.len() <= 300).then(|| put(text, Span::empty(place.start), &format!("{other}\n")))
        }
        11 if !parts.stmts.is_empty() => Some(put(text, random.pick(&parts.stmts).0, "()")),
        _ => None,
    }
}

/// `code`, a part of `stmt`, computed before it and used by a name.
fn name_first(text: &str, stmt: Span, code: Span, random: &mut Random) -> String {
    let n = random.below(1000);
    let value = cut(text, code);
    let (before, used) = match random.below(5) {
        0 => (format!("let z{n} = {value}"), format!("z{n}")),
        1 => (format!("let z{n} = () => {value}"), format!("z{n}()")),
        2 => (
            format!("let z{n} = {value}\nlet y{n} = z{n}"),
            format!("y{n}"),
        ),
        3 => (
            format!("let z{n} = {value}\nlet y{n} = () => z{n}"),
            format!("y{n}()"),
        ),
        _ => (
            format!("let mut z{n} = {value}\nlet y{n} = z{n}"),
            format!("y{n}"),
        ),
    };
    let changed = put(text, code, &used);
    put(&changed, Span::empty(stmt.start), &format!("{before}\n"))
}

fn cut(text: &str, span: Span) -> &str {
    &text[span.start as usize..span.end as usize]
}

fn put(text: &str, span: Span, with: &str) -> String {
    format!(
        "{}{with}{}",
        &text[..span.start as usize],
        &text[span.end as usize..]
    )
}

/// The places of a program that can be changed.
#[derive(Default)]
struct Parts {
    exprs: Vec<Span>,
    types: Vec<Span>,
    /// `: t` after a name.
    annotations: Vec<Span>,
    /// Each statement, with the expressions that it computes itself: not
    /// those in a function, a block or a branch inside it.
    stmts: Vec<(Span, Vec<Span>)>,
}

impl Parts {
    fn items(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Let(binding) => self.binding(binding, &mut Vec::new()),
                ItemKind::LetRec(bindings) => bindings.iter().for_each(|b| self.inner(&b.value)),
                ItemKind::Module { items, .. } | ItemKind::Impl { items, .. } => self.items(items),
                ItemKind::Derive(derive) => self.items(&derive.items),
                ItemKind::Type(item) => item.defs.iter().for_each(|def| self.type_body(&def.body)),
                ItemKind::LetDecl { .. }
                | ItemKind::Trait { .. }
                | ItemKind::Open(_)
                | ItemKind::Include(_) => {}
            }
        }
    }

    fn type_body(&mut self, body: &TypeBody) {
        match body {
            TypeBody::Alias(ty) => self.types.push(ty.span),
            TypeBody::Record(entries) => self.entries(entries),
            TypeBody::Variant(constructors) => {
                for constructor in constructors {
                    match &constructor.payload {
                        Some(Payload::Tuple(types)) => {
                            self.types.extend(types.iter().map(|ty| ty.span));
                        }
                        Some(Payload::Record(entries)) => self.entries(entries),
                        None => {}
                    }
                }
            }
        }
    }

    fn entries(&mut self, entries: &[RecordEntry]) {
        for entry in entries {
            match entry {
                RecordEntry::Field(field) => {
                    self.types.push(field.ty.span);
                    for decorator in &field.decorators {
                        (decorator.args.iter().flatten()).for_each(|arg| self.inner(arg));
                    }
                }
                RecordEntry::Spread(spread) => self.types.push(spread.ty.span),
            }
        }
    }

    fn annotation(&mut self, after: Span, ty: Option<&TypeExpr>) {
        if let Some(ty) = ty {
            self.types.push(ty.span);
            self.annotations.push(Span::new(after.end, ty.span.end));
        }
    }

    fn binding(&mut self, binding: &Let, own: &mut Vec<Span>) {
        self.annotation(binding.pattern.span, binding.annotation.as_ref());
        self.expr(&binding.value, own);
        if let Some(block) = &binding.else_block {
            self.inner(block);
        }
    }

    /// An expression that the statement around it does not compute itself.
    fn inner(&mut self, expr: &Expr) {
        self.expr(expr, &mut Vec::new());
    }

    fn block(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            let mut own = Vec::new();
            match &stmt.kind {
                StmtKind::Let(binding) => self.binding(binding, &mut own),
                StmtKind::LetRec(bindings) => bindings.iter().for_each(|b| self.inner(&b.value)),
                StmtKind::Expr(expr) => self.expr(expr, &mut own),
                StmtKind::Open(_) => {}
            }
            self.stmts.push((stmt.span, own));
        }
    }

    fn function(&mut self, function: &Function) {
        for param in &function.params {
            match &param.kind {
                ParamKind::Positional {
                    pattern,
                    annotation,
                    ..
                } => self.annotation(pattern.span, annotation.as_ref()),
                ParamKind::Labeled {
                    label,
                    annotation,
                    default,
                } => {
                    self.annotation(label.span, annotation.as_ref());
                    if let Some(ParamDefault::Value(value)) = default {
                        self.inner(value);
                    }
                }
            }
        }
        if let Some(ty) = &function.return_type {
            self.types.push(ty.span);
        }
        self.inner(&function.body);
    }

    fn args(&mut self, args: &[Arg], own: &mut Vec<Span>) {
        for arg in args {
            if let ArgKind::Positional(value)
            | ArgKind::Labeled {
                value: Some(value), ..
            } = &arg.kind
            {
                self.expr(value, own);
            }
        }
    }

    fn arms(&mut self, arms: &[Arm]) {
        for arm in arms {
            if let Some(guard) = &arm.guard {
                self.inner(guard);
            }
            self.inner(&arm.body);
        }
    }

    fn expr(&mut self, expr: &Expr, own: &mut Vec<Span>) {
        self.exprs.push(expr.span);
        own.push(expr.span);
        match &expr.kind {
            ExprKind::Int { .. }
            | ExprKind::Float { .. }
            | ExprKind::String(_)
            | ExprKind::Char(_)
            | ExprKind::Bool(_)
            | ExprKind::Unit
            | ExprKind::Var(_)
            | ExprKind::Constructor(_)
            | ExprKind::Break
            | ExprKind::Continue
            | ExprKind::Return(None) => {}
            ExprKind::Template(parts) => {
                for part in parts {
                    if let TemplatePart::Expr(expr) = part {
                        self.expr(expr, own);
                    }
                }
            }
            ExprKind::Block(stmts) => self.block(stmts),
            ExprKind::Record { spread, fields } => {
                if let Some(spread) = spread {
                    self.expr(spread, own);
                }
                (fields.iter().filter_map(|f| f.value.as_ref())).for_each(|v| self.expr(v, own));
            }
            ExprKind::Function(function) => self.function(function),
            ExprKind::Tuple(parts) | ExprKind::Array(parts) => {
                parts.iter().for_each(|part| self.expr(part, own));
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee, own);
                self.args(args, own);
            }
            ExprKind::Pipe { value, func, args } => {
                self.expr(value, own);
                self.expr(func, own);
                self.args(args.as_deref().unwrap_or_default(), own);
            }
            ExprKind::Field { value, .. }
            | ExprKind::Try(value)
            | ExprKind::Return(Some(value))
            | ExprKind::Unary { operand: value, .. } => self.expr(value, own),
            ExprKind::Index { value, index } => {
                self.expr(value, own);
                self.expr(index, own);
            }
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs, own);
                self.expr(rhs, own);
            }
            ExprKind::Assign { target, value } => {
                self.inner(target);
                self.expr(value, own);
            }
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.expr(cond, own);
                self.inner(then_block);
                if let Some(branch) = else_branch {
                    self.inner(branch);
                }
            }
            ExprKind::Switch { value, arms } | ExprKind::TryCatch { value, arms } => {
                self.expr(value, own);
                self.arms(arms);
            }
            ExprKind::For { iter, body, .. } => {
                match iter {
                    ForIter::Range { start, end, .. } => {
                        self.expr(start, own);
                        self.expr(end, own);
                    }
                    ForIter::Each(items) => self.expr(items, own),
                }
                self.inner(body);
            }
            ExprKind::While { cond, body } => {
                self.inner(cond);
                self.inner(body);
            }
        }
    }
}
