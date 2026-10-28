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
        ItemKind::Let(item) => {
            let annotation = match &item.annotation {
                Some(ty) => format!(" : {}", type_expr(ty)),
                None => String::new(),
            };
            writeln!(
                out,
                "{pad}(let{vis} {}{annotation} {})",
                item.name.text,
                expr(&item.value)
            )
        }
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

pub fn expr(expr: &Expr) -> String {
    match &expr.kind {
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
    }
}
