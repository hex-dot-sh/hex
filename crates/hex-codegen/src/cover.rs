//! The blocks of `hex test -cover` (stdlib §7, T164, D167).
//!
//! As `go test -cover` does, the code is split into blocks of statements
//! that run together, each with a counter ([`crate::ir::Stmt::Cover`]),
//! and a block counts as many statements as it holds. The split is made
//! here, on the syntax tree of the files measured, before lowering, so
//! that a function no test reaches has its blocks too, and every backend
//! gets the same counters: lowering marks a block where it lowers the
//! statement or the expression it starts with ([`Plan::at_stmt`],
//! [`Plan::at_body`]).
//!
//! What is measured is the body of each function and closure:
//! - each body is a block, or several: a `{ ... }` body is split after
//!   each statement that holds a branch (`if`, `switch`, a loop,
//!   `let ... else`, a closure, a block), or that may leave early (`try`,
//!   `return`, `break`, `continue`, `panic`), since what follows it may
//!   not run;
//! - each branch is a body: `if` and `else`, a case of `switch`, the
//!   body of a loop, the `else` of `let ... else`; a body that is not a
//!   block, as `| None => 0` or `x => x + 1`, is one statement.
//!
//! A block runs from its first statement to the end of its last, or, if
//! the last holds a branch, to where the first branch starts (the `{` of
//! an `if`), as Go draws it. Top-level values count only the closures in
//! them; generated code and the standard library count nothing.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::{SourceFile, Span};

/// How a counter counts (`-covermode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Whether the block ran: the default.
    Set,
    /// How many times it ran. Tests run at the same time on several
    /// threads, so this adds atomically, as `atomic` does.
    Count,
    /// The same, under Go's other name.
    Atomic,
}

impl Mode {
    /// The mode named `text`, as `-covermode` takes it.
    pub fn parse(text: &str) -> Option<Mode> {
        match text {
            "set" => Some(Mode::Set),
            "count" => Some(Mode::Count),
            "atomic" => Some(Mode::Atomic),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Set => "set",
            Mode::Count => "count",
            Mode::Atomic => "atomic",
        }
    }
}

/// What `hex test -cover` measures: the files by id (as in
/// `hex_types::Resolution::files`), and how.
#[derive(Clone, Debug)]
pub struct Options {
    pub files: Vec<u32>,
    pub mode: Mode,
}

/// The blocks of the files measured, each with its counter by index.
#[derive(Debug, Default)]
pub struct Plan {
    blocks: Vec<Block>,
    functions: Vec<Func>,
    /// The counter of the block that starts with the statement of this
    /// span, in a list of statements.
    stmts: HashMap<(u32, u32), u32>,
    /// The counter of the body that is the expression of this span, not a
    /// block: a case of `switch`, a function's body without braces, the
    /// `if` after `else`.
    bodies: HashMap<(u32, u32), u32>,
    mode: Option<Mode>,
}

#[derive(Debug)]
struct Block {
    /// Its function, in [`Plan::functions`].
    func: u32,
    /// Where it starts and ends, as line and byte column, 1-based, the end
    /// just past its last character (Go's profile counts bytes).
    start: (u32, u32),
    end: (u32, u32),
    stmts: u32,
}

#[derive(Debug)]
struct Func {
    file: String,
    line: u32,
    /// As written in its file: `area`, `Shape.area`, `Show[t].show`.
    name: String,
}

impl Plan {
    /// The blocks of `files`, each a file and its syntax tree, but for the
    /// top-level bindings whose names have a span in `skip`: the examples
    /// of doc comments, which are tests (D114).
    pub fn new(files: &[(&SourceFile, &SourceModule)], skip: &HashSet<Span>, mode: Mode) -> Plan {
        let mut plan = Plan {
            mode: Some(mode),
            ..Plan::default()
        };
        for (file, module) in files {
            let mut planner = Planner {
                file,
                plan: &mut plan,
                skip,
                func: 0,
            };
            planner.items(&module.items, "");
        }
        plan
    }

    /// How many counters there are.
    pub fn counters(&self) -> u32 {
        self.blocks.len() as u32
    }

    /// Whether the counters count, rather than being set once.
    pub fn counting(&self) -> bool {
        self.mode.is_some_and(|m| m != Mode::Set)
    }

    /// The counter of the block that starts with `stmt`.
    pub fn at_stmt(&self, stmt: &Stmt) -> Option<u32> {
        self.stmts.get(&key(stmt.span)).copied()
    }

    /// The counter of the body that is `expr`, when it is not a block.
    pub fn at_body(&self, expr: &Expr) -> Option<u32> {
        self.bodies.get(&key(expr.span)).copied()
    }

    /// What the runtime reads to report (`hex_runtime::cover`): `mode`,
    /// then a line `f` for each function (file, line, name) and a line
    /// `b` for each counter (function, place as in Go's profile, number
    /// of statements), fields apart by tabs.
    pub fn describe(&self) -> String {
        let mut text = format!("mode\t{}\n", self.mode.map_or("set", Mode::name));
        for f in &self.functions {
            text.push_str(&format!("f\t{}\t{}\t{}\n", f.file, f.line, f.name));
        }
        for b in &self.blocks {
            text.push_str(&format!(
                "b\t{}\t{}.{},{}.{}\t{}\n",
                b.func, b.start.0, b.start.1, b.end.0, b.end.1, b.stmts
            ));
        }
        text
    }
}

fn key(span: Span) -> (u32, u32) {
    (span.start, span.end)
}

struct Planner<'p, 'f> {
    file: &'f SourceFile,
    plan: &'p mut Plan,
    skip: &'f HashSet<Span>,
    /// The function whose blocks are being found.
    func: u32,
}

impl Planner<'_, '_> {
    fn items(&mut self, items: &[Item], prefix: &str) {
        for item in items {
            match &item.kind {
                ItemKind::Let(binding) => {
                    let name = match &binding.pattern.kind {
                        PatternKind::Var(name) if self.skip.contains(&name.span) => continue,
                        PatternKind::Var(name) => name.text.as_str(),
                        _ => "_",
                    };
                    self.top(&format!("{prefix}{name}"), item.span, &binding.value);
                }
                ItemKind::LetRec(bindings) => {
                    for binding in bindings {
                        let name = format!("{prefix}{}", binding.name.text);
                        self.top(&name, binding.span, &binding.value);
                    }
                }
                ItemKind::Module { name, items } => {
                    self.items(items, &format!("{prefix}{}.", name.text))
                }
                // Named as lowering names them (T100).
                ItemKind::Impl {
                    trait_ref,
                    for_type,
                    items,
                    ..
                } => {
                    let head = match &for_type.kind {
                        TypeExprKind::Named { path, .. } => path.last().text.clone(),
                        _ => "_".to_string(),
                    };
                    let name = format!("{}[{head}]", trait_ref.path.last().text);
                    self.items(items, &format!("{prefix}{name}."));
                }
                _ => {}
            }
        }
    }

    /// A top-level binding `name`: a function, whose body is measured, or
    /// a value, whose closures are.
    fn top(&mut self, name: &str, span: Span, value: &Expr) {
        self.func = self.plan.functions.len() as u32;
        self.plan.functions.push(Func {
            file: self.file.name().to_string(),
            line: self.file.line_col(span.start).line,
            name: name.to_string(),
        });
        match &value.kind {
            ExprKind::Function(function) => self.function(function),
            _ => self.closures(value),
        }
    }

    /// The closures in `expr`, which is not in a function.
    fn closures(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Function(function) => self.function(function),
            _ => {
                for child in children(expr) {
                    self.closures(child);
                }
            }
        }
    }

    fn function(&mut self, function: &Function) {
        for param in &function.params {
            if let ParamKind::Labeled {
                default: Some(ParamDefault::Value(e)),
                ..
            } = &param.kind
            {
                self.closures(e);
            }
        }
        self.body(&function.body);
    }

    /// A body: its own blocks, then those of the branches in it.
    fn body(&mut self, expr: &Expr) {
        if let ExprKind::Block(stmts) = &expr.kind {
            return self.stmts(stmts);
        }
        let end = first_branch(expr, self.file).unwrap_or(expr.span.end);
        let counter = self.block(expr.span.start, end, 1);
        self.plan.bodies.insert(key(expr.span), counter);
        self.inner(expr);
    }

    /// The statements of a block, cut into blocks after each one that
    /// branches.
    fn stmts(&mut self, stmts: &[Stmt]) {
        let mut next = 0;
        while next < stmts.len() {
            let first = next;
            while next < stmts.len() {
                next += 1;
                if ends_block(&stmts[next - 1]) {
                    break;
                }
            }
            let run = &stmts[first..next];
            let counted = run
                .iter()
                .filter(|s| !matches!(s.kind, StmtKind::Open(_)))
                .count() as u32;
            if counted > 0 {
                let last = &run[run.len() - 1];
                let end = first_branch_stmt(last, self.file).unwrap_or(last.span.end);
                let counter = self.block(run[0].span.start, end, counted);
                self.plan.stmts.insert(key(run[0].span), counter);
            }
            for stmt in run {
                self.inner_stmt(stmt);
            }
        }
    }

    fn block(&mut self, start: u32, end: u32, stmts: u32) -> u32 {
        let counter = self.plan.blocks.len() as u32;
        self.plan.blocks.push(Block {
            func: self.func,
            start: self.place(start),
            end: self.place(end.max(start)),
            stmts,
        });
        counter
    }

    /// The line and byte column of `offset`.
    fn place(&self, offset: u32) -> (u32, u32) {
        let line = self.file.line_col(offset).line;
        let start = self.file.line_span(line).start;
        (line, offset.saturating_sub(start) + 1)
    }

    fn inner_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let(binding) => {
                self.inner(&binding.value);
                if let Some(e) = &binding.else_block {
                    self.body(e);
                }
            }
            StmtKind::LetRec(bindings) => {
                for binding in bindings {
                    self.inner(&binding.value);
                }
            }
            StmtKind::Expr(e) => self.inner(e),
            StmtKind::Open(_) => {}
        }
    }

    /// The bodies inside `expr`, a part of a block.
    fn inner(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.inner(cond);
                self.body(then_block);
                if let Some(e) = else_branch {
                    self.body(e);
                }
            }
            ExprKind::Switch { value, arms } | ExprKind::TryCatch { value, arms } => {
                self.inner(value);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.inner(guard);
                    }
                    self.body(&arm.body);
                }
            }
            ExprKind::For { iter, body, .. } => {
                match iter {
                    ForIter::Range { start, end, .. } => {
                        self.inner(start);
                        self.inner(end);
                    }
                    ForIter::Each(items) => self.inner(items),
                }
                self.body(body);
            }
            ExprKind::While { cond, body } => {
                self.inner(cond);
                self.body(body);
            }
            ExprKind::Function(function) => self.function(function),
            ExprKind::Block(stmts) => self.stmts(stmts),
            _ => {
                for child in children(expr) {
                    self.inner(child);
                }
            }
        }
    }
}

/// Whether a block ends after `stmt`: it branches, or may leave early.
fn ends_block(stmt: &Stmt) -> bool {
    match &stmt.kind {
        StmtKind::Let(binding) => binding.else_block.is_some() || branches(&binding.value),
        StmtKind::LetRec(_) => true,
        StmtKind::Expr(e) => branches(e),
        StmtKind::Open(_) => false,
    }
}

fn branches(expr: &Expr) -> bool {
    let here = match &expr.kind {
        ExprKind::If { .. }
        | ExprKind::Switch { .. }
        | ExprKind::For { .. }
        | ExprKind::While { .. }
        | ExprKind::Function(_)
        | ExprKind::Block(_)
        | ExprKind::Try(_)
        | ExprKind::TryCatch { .. }
        | ExprKind::Return(_)
        | ExprKind::Break
        | ExprKind::Continue => true,
        // As Go, by its name alone.
        ExprKind::Call { callee, .. } => matches!(&callee.kind,
            ExprKind::Var(path) if path.segments.len() == 1 && path.last().text == "panic"),
        _ => false,
    };
    here || children(expr).into_iter().any(branches)
}

/// Where the first branch in `stmt` starts, if it has one.
fn first_branch_stmt(stmt: &Stmt, file: &SourceFile) -> Option<u32> {
    match &stmt.kind {
        StmtKind::Let(binding) => first_branch(&binding.value, file)
            .or_else(|| binding.else_block.as_ref().map(|e| e.span.start)),
        StmtKind::LetRec(bindings) => bindings
            .iter()
            .find_map(|binding| first_branch(&binding.value, file)),
        StmtKind::Expr(e) => first_branch(e, file),
        StmtKind::Open(_) => None,
    }
}

/// Where the first body in `expr` starts, in the order written: the `{`
/// of an `if`, a loop or a `switch`, or the body of a closure.
fn first_branch(expr: &Expr, file: &SourceFile) -> Option<u32> {
    match &expr.kind {
        ExprKind::If {
            cond, then_block, ..
        } => first_branch(cond, file).or(Some(then_block.span.start)),
        ExprKind::Switch { value, .. } | ExprKind::TryCatch { value, .. } => {
            first_branch(value, file).or_else(|| Some(brace_after(file, value.span.end)))
        }
        ExprKind::For { iter, body, .. } => {
            let found = match iter {
                ForIter::Range { start, end, .. } => {
                    first_branch(start, file).or_else(|| first_branch(end, file))
                }
                ForIter::Each(items) => first_branch(items, file),
            };
            found.or(Some(body.span.start))
        }
        ExprKind::While { cond, body } => first_branch(cond, file).or(Some(body.span.start)),
        ExprKind::Function(function) => function
            .params
            .iter()
            .find_map(|param| match &param.kind {
                ParamKind::Labeled {
                    default: Some(ParamDefault::Value(e)),
                    ..
                } => first_branch(e, file),
                _ => None,
            })
            .or(Some(function.body.span.start)),
        ExprKind::Block(_) => Some(expr.span.start),
        _ => children(expr)
            .into_iter()
            .find_map(|child| first_branch(child, file)),
    }
}

/// The offset of the first `{` at or after `offset`: the one that opens
/// the cases of a `switch`.
fn brace_after(file: &SourceFile, offset: u32) -> u32 {
    let from = offset.saturating_sub(file.base()) as usize;
    let text = file.text();
    match text.get(from..).and_then(|rest| rest.find('{')) {
        Some(at) => offset + at as u32,
        None => offset,
    }
}

/// The expressions directly in `expr`, in the order written.
fn children(expr: &Expr) -> Vec<&Expr> {
    let mut out = Vec::new();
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
                if let TemplatePart::Expr(e) = part {
                    out.push(e);
                }
            }
        }
        ExprKind::Block(stmts) => {
            for stmt in stmts {
                match &stmt.kind {
                    StmtKind::Let(binding) => {
                        out.push(&binding.value);
                        if let Some(e) = &binding.else_block {
                            out.push(e);
                        }
                    }
                    StmtKind::LetRec(bindings) => out.extend(bindings.iter().map(|b| &b.value)),
                    StmtKind::Open(_) => {}
                    StmtKind::Expr(e) => out.push(e),
                }
            }
        }
        ExprKind::Record { spread, fields } => {
            out.extend(spread.as_deref());
            out.extend(fields.iter().filter_map(|f| f.value.as_ref()));
        }
        ExprKind::Function(function) => {
            for param in &function.params {
                if let ParamKind::Labeled {
                    default: Some(ParamDefault::Value(e)),
                    ..
                } = &param.kind
                {
                    out.push(e);
                }
            }
            out.push(&function.body);
        }
        ExprKind::Tuple(elements) | ExprKind::Array(elements) => out.extend(elements),
        ExprKind::Call { callee, args } => {
            out.push(callee);
            out.extend(args.iter().filter_map(arg));
        }
        ExprKind::Field { value, .. } | ExprKind::Try(value) | ExprKind::Return(Some(value)) => {
            out.push(value)
        }
        ExprKind::Unary { operand, .. } => out.push(operand),
        ExprKind::Index { value, index } => out.extend([&**value, &**index]),
        ExprKind::Pipe { value, func, args } => {
            out.extend([&**value, &**func]);
            if let Some(args) = args {
                out.extend(args.iter().filter_map(arg));
            }
        }
        ExprKind::Binary { lhs, rhs, .. } => out.extend([&**lhs, &**rhs]),
        ExprKind::Assign { target, value } => out.extend([&**target, &**value]),
        ExprKind::If {
            cond,
            then_block,
            else_branch,
        } => {
            out.extend([&**cond, &**then_block]);
            out.extend(else_branch.as_deref());
        }
        ExprKind::Switch { value, arms } | ExprKind::TryCatch { value, arms } => {
            out.push(value);
            for arm in arms {
                out.extend(arm.guard.as_ref());
                out.push(&arm.body);
            }
        }
        ExprKind::For { iter, body, .. } => {
            match iter {
                ForIter::Range { start, end, .. } => out.extend([&**start, &**end]),
                ForIter::Each(items) => out.push(items),
            }
            out.push(body);
        }
        ExprKind::While { cond, body } => out.extend([&**cond, &**body]),
    }
    out
}

fn arg(arg: &Arg) -> Option<&Expr> {
    match &arg.kind {
        ArgKind::Positional(e) | ArgKind::Labeled { value: Some(e), .. } => Some(e),
        ArgKind::Labeled { value: None, .. } | ArgKind::Placeholder | ArgKind::Partial => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(text: &str) -> String {
        let file = SourceFile::new("src/shapes.hex", text);
        let parsed = hex_syntax::parse(&file);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        Plan::new(&[(&file, &parsed.module)], &HashSet::new(), Mode::Set).describe()
    }

    #[test]
    fn blocks_end_at_branches_and_early_exits() {
        // A run of statements is one block, cut after the `try` and after
        // the `if`, whose block ends at its `{`; each branch is a block,
        // and a case that is not a block is one statement.
        let text = "\
let area = (s: int): result<int, string> => {
  let a = s * 2
  let b = try check(a)
  if b > 3 {
    Console.log(\"big\")
  } else {
    Console.log(\"small\")
  }
  b + 1
}

let name = (n: int) => switch n {
| 0 => \"zero\"
| _ => {
    let s = \"many\"
    s
  }
}

let handlers = [x => x + 1]
let limit = 3
";
        insta::assert_snapshot!(plan(text), @r"
        mode	set
        f	src/shapes.hex	1	area
        f	src/shapes.hex	12	name
        f	src/shapes.hex	20	handlers
        f	src/shapes.hex	21	limit
        b	0	2.3,3.23	2
        b	0	4.3,4.12	1
        b	0	5.5,5.23	1
        b	0	7.5,7.25	1
        b	0	9.3,9.8	1
        b	1	12.24,12.33	1
        b	1	13.8,13.14	1
        b	1	15.5,16.6	2
        b	2	20.22,20.27	1
        ");
    }
}
