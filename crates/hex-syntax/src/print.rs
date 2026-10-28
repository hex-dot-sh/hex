//! A compact, fully parenthesized dump of the syntax tree, for snapshot
//! tests. Spans are left out; error snapshots show positions instead.

use std::fmt::Write;

use crate::ast::*;

pub fn print_module(module: &SourceModule) -> String {
    let mut out = String::new();
    for item in &module.items {
        print_item(&mut out, item, 0);
    }
    out
}

fn print_item(out: &mut String, item: &Item, indent: usize) {
    let pad = "  ".repeat(indent);
    for decorator in &item.decorators {
        let _ = write!(out, "{pad}@{}", path(&decorator.name));
        if let Some(args) = &decorator.args {
            let args: Vec<String> = args.iter().map(expr).collect();
            let _ = write!(out, "({})", args.join(", "));
        }
        out.push('\n');
    }
    let vis = match item.visibility {
        Visibility::Private => "",
        Visibility::Package => " pub(package)",
        Visibility::Public => " pub",
    };
    let _ = match &item.kind {
        ItemKind::Let(binding) => writeln!(out, "{pad}(let{vis} {})", let_body(binding)),
        ItemKind::Type(item) => {
            let opaque = if item.opaque { " opaque" } else { "" };
            let _ = write!(out, "{pad}(type{vis}{opaque} {}", item.name.text);
            if !item.params.is_empty() {
                let params: Vec<&str> = item.params.iter().map(|p| p.text.as_str()).collect();
                let _ = write!(out, "<{}>", params.join(", "));
            }
            writeln!(out, " = {})", type_expr(&item.definition))
        }
        ItemKind::Module { name, items } => {
            let _ = write!(out, "{pad}(module{vis} {}", name.text);
            for item in items {
                out.push('\n');
                print_item(out, item, indent + 1);
                out.pop();
            }
            writeln!(out, ")")
        }
        ItemKind::Open(p) => writeln!(out, "{pad}(open{vis} {})", path(p)),
        ItemKind::Include(p) => writeln!(out, "{pad}(include{vis} {})", path(p)),
    };
}

/// `mut x : int value`, the part of a `let` after its keyword.
fn let_body(binding: &Let) -> String {
    let mutable = if binding.mutable { "mut " } else { "" };
    let annotation = match &binding.annotation {
        Some(ty) => format!(" : {}", type_expr(ty)),
        None => String::new(),
    };
    format!(
        "{mutable}{}{annotation} {}",
        binding.name.text,
        expr(&binding.value)
    )
}

fn stmt(stmt: &Stmt) -> String {
    match &stmt.kind {
        StmtKind::Let(binding) => format!("(let {})", let_body(binding)),
        StmtKind::Open(p) => format!("(open {})", path(p)),
        StmtKind::Expr(e) => expr(e),
    }
}

fn path(path: &Path) -> String {
    let segments: Vec<&str> = path.segments.iter().map(|s| s.text.as_str()).collect();
    segments.join(".")
}

pub fn type_expr(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeExprKind::Var(name) => name.text.clone(),
        TypeExprKind::Named { path: p, args } if args.is_empty() => path(p),
        TypeExprKind::Named { path: p, args } => {
            let args: Vec<String> = args.iter().map(type_expr).collect();
            format!("{}<{}>", path(p), args.join(", "))
        }
    }
}

pub fn expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Int { digits, suffix } => {
            format!("{digits}{}", suffix.map_or("", |s| s.as_str()))
        }
        ExprKind::Float { digits, suffix } => {
            format!("{digits}{}", suffix.map_or("", |s| s.as_str()))
        }
        ExprKind::String(value) => format!("{value:?}"),
        ExprKind::Char(value) => format!("{value:?}"),
        ExprKind::Bool(value) => value.to_string(),
        ExprKind::Unit => "()".to_string(),
        ExprKind::Var(p) | ExprKind::Constructor(p) => path(p),
        ExprKind::Template(parts) => {
            let parts: Vec<String> = parts
                .iter()
                .map(|part| match part {
                    TemplatePart::Text(text) => format!("{text:?}"),
                    TemplatePart::Expr(e) => expr(e),
                })
                .collect();
            list("template", parts)
        }
        ExprKind::Block(stmts) => list("block", stmts.iter().map(stmt)),
        ExprKind::Record { spread, fields } => {
            let spread = spread.iter().map(|value| format!("(... {})", expr(value)));
            let fields = fields.iter().map(|field| match &field.value {
                None => field.name.text.clone(),
                Some(value) => {
                    let optional = if field.optional { "? " } else { "" };
                    format!("({} {optional}{})", field.name.text, expr(value))
                }
            });
            list("record", spread.chain(fields))
        }
        ExprKind::Assign { target, value } => format!("(= {} {})", expr(target), expr(value)),
        ExprKind::Tuple(elements) => list("tuple", elements.iter().map(expr)),
        ExprKind::Array(elements) => list("array", elements.iter().map(expr)),
        ExprKind::Call { callee, args } => list(
            "call",
            std::iter::once(callee.as_ref()).chain(args).map(expr),
        ),
        ExprKind::Field { value, name } => format!("(. {} {})", expr(value), name.text),
        ExprKind::Index { value, index } => format!("(index {} {})", expr(value), expr(index)),
        ExprKind::Pipe { value, func, args } => match args {
            None => format!("(-> {} {})", expr(value), expr(func)),
            Some(args) => {
                let call = list(&expr(func), args.iter().map(expr));
                format!("(-> {} {call})", expr(value))
            }
        },
        ExprKind::Try(value) => format!("(? {})", expr(value)),
        ExprKind::Unary { op, operand } => {
            let op = match op {
                UnaryOp::Neg => "-",
                UnaryOp::Not => "!",
            };
            format!("({op} {})", expr(operand))
        }
        ExprKind::Binary { op, lhs, rhs, .. } => {
            format!("({} {} {})", op.as_str(), expr(lhs), expr(rhs))
        }
    }
}

/// `(head a b c)`, or `(head)` with nothing after it.
fn list(head: &str, items: impl IntoIterator<Item = String>) -> String {
    let mut out = format!("({head}");
    for item in items {
        out.push(' ');
        out.push_str(&item);
    }
    out.push(')');
    out
}
