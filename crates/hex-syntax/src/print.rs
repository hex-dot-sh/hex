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
    for d in &item.decorators {
        let _ = writeln!(out, "{pad}{}", decorator(d));
    }
    let vis = match item.visibility {
        Visibility::Private => "",
        Visibility::Package => " pub(package)",
        Visibility::Public => " pub",
    };
    let _ = match &item.kind {
        ItemKind::Let(binding) => writeln!(out, "{pad}(let{vis} {})", let_body(binding)),
        ItemKind::LetRec(bindings) => writeln!(out, "{pad}(let{vis} rec {})", rec_body(bindings)),
        ItemKind::Type(item) => {
            let opaque = if item.opaque { " opaque" } else { "" };
            let rec_ = if item.rec_ { " rec" } else { "" };
            let defs: Vec<String> = item.defs.iter().map(type_def).collect();
            writeln!(out, "{pad}(type{vis}{opaque}{rec_} {})", defs.join(" and "))
        }
        ItemKind::LetDecl {
            name,
            annotation,
            bounds,
        } => {
            let bounds: String = bounds
                .iter()
                .map(|b| format!(" where {}: {}", b.var.text, path(&b.trait_name)))
                .collect();
            writeln!(
                out,
                "{pad}(let{vis} {} : {}{bounds})",
                name.text,
                type_expr(annotation)
            )
        }
        ItemKind::Module { name, items } => {
            let _ = write!(out, "{pad}(module{vis} {}", name.text);
            print_items(out, items, indent);
            writeln!(out, ")")
        }
        ItemKind::Trait {
            name,
            params,
            members,
        } => {
            let _ = write!(out, "{pad}(trait{vis} {}", name.text);
            if !params.is_empty() {
                let params: Vec<&str> = params.iter().map(|p| p.text.as_str()).collect();
                let _ = write!(out, "<{}>", params.join(", "));
            }
            print_items(out, members, indent);
            writeln!(out, ")")
        }
        ItemKind::Impl {
            trait_ref,
            for_type,
            bounds,
            items,
        } => {
            let mut head = path(&trait_ref.path);
            if !trait_ref.args.is_empty() {
                let args: Vec<String> = trait_ref.args.iter().map(type_expr).collect();
                head.push_str(&format!("<{}>", args.join(", ")));
            }
            let _ = write!(out, "{pad}(impl{vis} {head} for {}", type_expr(for_type));
            for bound in bounds {
                let _ = write!(
                    out,
                    " (where {}: {})",
                    bound.var.text,
                    path(&bound.trait_name)
                );
            }
            print_items(out, items, indent);
            writeln!(out, ")")
        }
        ItemKind::Derive(derive) => {
            let mut head = path(&derive.trait_ref.path);
            if !derive.trait_ref.args.is_empty() {
                let args: Vec<String> = derive.trait_ref.args.iter().map(type_expr).collect();
                head.push_str(&format!("<{}>", args.join(", ")));
            }
            let _ = write!(out, "{pad}(derive{vis} {head} for {}", derive.shape.word());
            for bound in &derive.bounds {
                let _ = write!(
                    out,
                    " (where {}: {})",
                    bound.var.text,
                    path(&bound.trait_name)
                );
            }
            print_items(out, &derive.items, indent);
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
    let else_block = match &binding.else_block {
        Some(block) => format!(" else {}", expr(block)),
        None => String::new(),
    };
    format!(
        "{mutable}{}{annotation} {}{else_block}",
        pattern(&binding.pattern),
        expr(&binding.value)
    )
}

/// `f v and g : t w`, the part of a `let rec` after its keywords.
fn rec_body(bindings: &[RecBinding]) -> String {
    let bindings: Vec<String> = bindings
        .iter()
        .map(|binding| {
            let annotation = match &binding.annotation {
                Some(ty) => format!(" : {}", type_expr(ty)),
                None => String::new(),
            };
            format!("{}{annotation} {}", binding.name.text, expr(&binding.value))
        })
        .collect();
    bindings.join(" and ")
}

fn stmt(stmt: &Stmt) -> String {
    match &stmt.kind {
        StmtKind::Let(binding) => format!("(let {})", let_body(binding)),
        StmtKind::LetRec(bindings) => format!("(let rec {})", rec_body(bindings)),
        StmtKind::Open(p) => format!("(open {})", path(p)),
        StmtKind::Expr(e) => expr(e),
    }
}

/// The items of a module, trait or impl, one per line, indented.
fn print_items(out: &mut String, items: &[Item], indent: usize) {
    for item in items {
        out.push('\n');
        print_item(out, item, indent + 1);
        out.pop();
    }
}

fn decorator(decorator: &Decorator) -> String {
    let mut out = format!("@{}", path(&decorator.name));
    if let Some(args) = &decorator.args {
        let mut args: Vec<String> = args.iter().map(expr).collect();
        for arg in &decorator.labeled {
            args.push(format!("~{}={}", arg.label.text, expr(&arg.value)));
        }
        out.push_str(&format!("({})", args.join(", ")));
    }
    out
}

fn path(path: &Path) -> String {
    let segments: Vec<&str> = path.segments.iter().map(|s| s.text.as_str()).collect();
    segments.join(".")
}

/// `name<'a> = body`, with records and variants written much as in
/// source.
fn type_def(def: &TypeDef) -> String {
    let mut out: String = (def.decorators.iter())
        .map(|d| format!("{} ", decorator(d)))
        .collect();
    out.push_str(&def.name.text);
    if !def.params.is_empty() {
        let params: Vec<&str> = def.params.iter().map(|p| p.text.as_str()).collect();
        out.push_str(&format!("<{}>", params.join(", ")));
    }
    let body = match &def.body {
        TypeBody::Alias(ty) => type_expr(ty),
        TypeBody::Record(fields) => record_type(fields),
        TypeBody::Variant(constructors) => {
            let constructors = constructors.iter().map(|c| {
                let decorators: String = c
                    .decorators
                    .iter()
                    .map(|d| format!("{} ", decorator(d)))
                    .collect();
                let ctor = match &c.payload {
                    None => c.name.text.clone(),
                    Some(Payload::Record(fields)) => {
                        format!("{}({})", c.name.text, record_type(fields))
                    }
                    Some(Payload::Tuple(types)) => {
                        let types: Vec<String> = types.iter().map(type_expr).collect();
                        format!("{}({})", c.name.text, types.join(", "))
                    }
                };
                format!("{decorators}{ctor}")
            });
            list("|", constructors)
        }
    };
    format!("{out} = {body}")
}

fn record_type(entries: &[RecordEntry]) -> String {
    let fields: Vec<String> = entries
        .iter()
        .map(|entry| {
            let field = match entry {
                RecordEntry::Field(field) => field,
                RecordEntry::Spread(spread) => return format!("...{}", type_expr(&spread.ty)),
            };
            let decorators: String = field
                .decorators
                .iter()
                .map(|d| format!("{} ", decorator(d)))
                .collect();
            let mutable = if field.mutable { "mut " } else { "" };
            let optional = if field.optional { "?" } else { "" };
            format!(
                "{decorators}{mutable}{}{optional}: {}",
                field.name.text,
                type_expr(&field.ty)
            )
        })
        .collect();
    format!("{{{}}}", fields.join(", "))
}

pub fn type_expr(ty: &TypeExpr) -> String {
    match &ty.kind {
        TypeExprKind::Tuple(elements) => {
            let elements: Vec<String> = elements.iter().map(type_expr).collect();
            format!("({})", elements.join(", "))
        }
        TypeExprKind::Function { params, ret } => {
            let params: Vec<String> = params.iter().map(type_expr).collect();
            format!("(({}) => {})", params.join(", "), type_expr(ret))
        }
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
        ExprKind::Function(function) => {
            let params: Vec<String> = function.params.iter().map(param).collect();
            let mut out = format!("(fn [{}]", params.join(" "));
            if let Some(ty) = &function.return_type {
                out.push_str(&format!(" : {}", type_expr(ty)));
            }
            for bound in &function.bounds {
                out.push_str(&format!(
                    " where {}: {}",
                    bound.var.text,
                    path(&bound.trait_name)
                ));
            }
            format!("{out} {})", expr(&function.body))
        }
        ExprKind::If {
            cond,
            then_block,
            else_branch,
        } => {
            let else_branch = else_branch.iter().map(|e| expr(e));
            list(
                "if",
                [expr(cond), expr(then_block)]
                    .into_iter()
                    .chain(else_branch),
            )
        }
        ExprKind::Switch { value, arms } | ExprKind::TryCatch { value, arms } => {
            let head = match &e.kind {
                ExprKind::Switch { .. } => "switch",
                _ => "try-catch",
            };
            let arms = arms.iter().map(|arm| {
                let guard = match &arm.guard {
                    Some(guard) => format!(" (if {})", expr(guard)),
                    None => String::new(),
                };
                format!(
                    "(case {}{guard} {})",
                    pattern(&arm.pattern),
                    expr(&arm.body)
                )
            });
            list(head, std::iter::once(expr(value)).chain(arms))
        }
        ExprKind::For {
            pattern: p,
            iter,
            body,
        } => {
            let iter = match iter {
                ForIter::Range { start, end, down } => {
                    let word = if *down { "downto" } else { "to" };
                    format!("({word} {} {})", expr(start), expr(end))
                }
                ForIter::Each(items) => format!("(in {})", expr(items)),
            };
            format!("(for {} {iter} {})", pattern(p), expr(body))
        }
        ExprKind::While { cond, body } => format!("(while {} {})", expr(cond), expr(body)),
        ExprKind::Break => "break".to_string(),
        ExprKind::Continue => "continue".to_string(),
        ExprKind::Return(None) => "(return)".to_string(),
        ExprKind::Return(Some(value)) => format!("(return {})", expr(value)),
        ExprKind::Tuple(elements) => list("tuple", elements.iter().map(expr)),
        ExprKind::Array(elements) => list("array", elements.iter().map(expr)),
        ExprKind::Call { callee, args } => list(
            "call",
            std::iter::once(expr(callee)).chain(args.iter().map(arg)),
        ),
        ExprKind::Field { value, name } => format!("(. {} {})", expr(value), name.text),
        ExprKind::Index { value, index } => format!("(index {} {})", expr(value), expr(index)),
        ExprKind::Pipe { value, func, args } => match args {
            None => format!("(-> {} {})", expr(value), expr(func)),
            Some(args) => {
                let call = list(&expr(func), args.iter().map(arg));
                format!("(-> {} {call})", expr(value))
            }
        },
        ExprKind::Try(value) => format!("(try {})", expr(value)),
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

fn param(param: &Param) -> String {
    let annotated = |name: String, annotation: &Option<TypeExpr>| match annotation {
        Some(ty) => format!("({name} : {})", type_expr(ty)),
        None => name,
    };
    match &param.kind {
        ParamKind::Positional {
            mutable,
            pattern: p,
            annotation,
        } => {
            let name = format!("{}{}", if *mutable { "mut " } else { "" }, pattern(p));
            annotated(name, annotation)
        }
        ParamKind::Labeled {
            label,
            annotation,
            default,
        } => {
            let name = annotated(format!("~{}", label.text), annotation);
            match default {
                None => name,
                Some(ParamDefault::Optional) => format!("({name} =?)"),
                Some(ParamDefault::Value(value)) => format!("({name} = {})", expr(value)),
            }
        }
    }
}

fn arg(arg: &Arg) -> String {
    match &arg.kind {
        ArgKind::Positional(value) => expr(value),
        ArgKind::Labeled { label, value: None } => format!("~{}", label.text),
        ArgKind::Labeled {
            label,
            value: Some(value),
        } => format!("(~{} {})", label.text, expr(value)),
        ArgKind::Placeholder => "_".to_string(),
        ArgKind::Partial => "...".to_string(),
    }
}

pub fn pattern(p: &Pattern) -> String {
    match &p.kind {
        PatternKind::Wildcard => "_".to_string(),
        PatternKind::Var(name) => name.text.clone(),
        PatternKind::Literal(value) => literal(value),
        PatternKind::Range { start, end } => format!("(.. {} {})", literal(start), literal(end)),
        PatternKind::Unit => "()".to_string(),
        PatternKind::Constructor {
            path: c,
            args: None,
        } => path(c),
        PatternKind::Constructor {
            path: c,
            args: Some(args),
        } => list(&path(c), args.iter().map(pattern)),
        PatternKind::Tuple(elements) => list("tuple", elements.iter().map(pattern)),
        PatternKind::Record(fields) => list(
            "record",
            fields.iter().map(|field| match &field.pattern {
                None => field.name.text.clone(),
                Some(p) => format!("({} {})", field.name.text, pattern(p)),
            }),
        ),
        PatternKind::Array { elements, rest } => {
            let rest = rest.iter().map(|rest| format!("...{}", pattern(rest)));
            list("array", elements.iter().map(pattern).chain(rest))
        }
        PatternKind::Or(alternatives) => list("|", alternatives.iter().map(pattern)),
        PatternKind::As { pattern: p, name } => format!("(as {} {})", pattern(p), name.text),
    }
}

fn literal(literal: &Literal) -> String {
    let sign = |negative: &bool| if *negative { "-" } else { "" };
    match &literal.kind {
        LiteralKind::Int {
            negative,
            digits,
            suffix,
        } => format!(
            "{}{digits}{}",
            sign(negative),
            suffix.map_or("", |s| s.as_str())
        ),
        LiteralKind::Float {
            negative,
            digits,
            suffix,
        } => format!(
            "{}{digits}{}",
            sign(negative),
            suffix.map_or("", |s| s.as_str())
        ),
        LiteralKind::String(value) => format!("{value:?}"),
        LiteralKind::Char(value) => format!("{value:?}"),
        LiteralKind::Bool(value) => value.to_string(),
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
