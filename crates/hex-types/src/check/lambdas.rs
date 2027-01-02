//! The checker's side of tier 4 of the reflection layer
//! (`crate::reflect::lambda`, D150, T180): after the types are checked, it
//! finds the calls of a reader's functions, builds each one's tree as
//! plain data, runs the reader, and turns its reports into diagnostics at
//! their expressions. Nothing here knows what a reader does; `Query`'s is
//! `crate::query::lambdas`.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::*;
use hex_syntax::{Diagnostic, Span};

use super::Checker;
use crate::query::lambdas::{Compiled, QueryReader};
use crate::reflect::lambda::{
    self, Binary, Lambda, Layout, Node, NodeId, NodeKind, Reader, Report, Unary,
};
use crate::reflect::{Const, TypeShape};
use crate::resolve::DefId;
use crate::types::{DeclBody, Transparent};
use crate::{Trait, TyCon, Type};

/// A query read from a chain of `Query.*` calls (T180), with the span of
/// each of its nodes, for the errors a dialect gives when the program is
/// built.
#[derive(Clone, Debug)]
pub struct QueryInfo {
    pub compiled: Compiled,
    pub places: Vec<Span>,
}

/// Where a query is built: which one, and the expressions the program
/// computes there for its parameters, in order, each with the fields to
/// take from its value (none for the value itself; T182).
#[derive(Clone, Debug)]
pub struct QueryUse {
    pub query: usize,
    pub params: Vec<(Span, Vec<String>)>,
    /// The query value it is built on (T181), computed there too: its
    /// text is put inside this one's when it runs.
    pub source: Option<Span>,
}

/// The tree of one call being built: the spans of its nodes so far.
struct Build {
    places: Vec<Span>,
    /// The parameters of the lambdas around, innermost last.
    scopes: Vec<Vec<DefId>>,
}

impl Checker<'_> {
    /// Reads the chains of `Query.*` calls of the program's files (T180),
    /// once their types are checked. The tables come first: the query of
    /// all the rows of each is the value of its table. Each file is read
    /// with the `opaque` aliases it sees through, in `aliases`.
    pub(super) fn read_lambdas(
        &mut self,
        module: &SourceModule,
        aliases: &HashMap<u32, Transparent>,
    ) {
        let mut tables: Vec<(DefId, crate::query::Table)> = (self.out.tables.iter())
            .map(|(id, t)| (*id, t.clone()))
            .collect();
        tables.sort_by_key(|(id, _)| *id);
        for (id, table) in tables {
            let index = self.out.queries.len();
            let select = crate::query::lambdas::table_select(&table);
            let rows = crate::query::Query::Rows(select.clone());
            let mut first = select;
            first.limit = Some(crate::query::tree::Expr::Literal(
                crate::query::tree::Literal::Int(1),
            ));
            self.out.queries.push(QueryInfo {
                compiled: Compiled::of(rows, crate::query::Query::Rows(first)),
                places: Vec::new(),
            });
            self.out.computed.insert(
                (id, "tableOf".to_string()),
                Const::Fields(vec![
                    Const::Int(index as i128),
                    Const::Array(Vec::new()),
                    Const::Array(Vec::new()),
                ]),
            );
        }
        let reader = QueryReader;
        for loaded in &self.res.files {
            self.see_as_at(loaded.file.full_span(), aliases);
            // One without an error has none in its queries, and the types
            // of what they are made of are not there.
            if self.trusted.contains(&loaded.id) {
                continue;
            }
            for item in &loaded.module.items {
                self.lambdas_in_item(item, &reader);
            }
        }
        let items = match self.trusted.contains(&0) {
            true => &[][..],
            false => &module.items,
        };
        for item in items {
            self.see_as_at(item.span, aliases);
            self.lambdas_in_item(item, &reader);
        }
        self.lambdas_in_attributes(&reader, aliases);
    }

    /// Reads the calls in the arguments of attributes, at the types that
    /// each type has them with: a type spread copies them (D28).
    fn lambdas_in_attributes(&mut self, reader: &QueryReader, aliases: &HashMap<u32, Transparent>) {
        let mut attributes = std::mem::take(&mut self.out.derive_attrs);
        let mut types: Vec<DefId> = attributes.keys().copied().collect();
        types.sort();
        for id in types {
            let mut records = attributes.remove(&id).unwrap_or_default();
            for record in &mut records {
                self.see_as_at(record.span, aliases);
                std::mem::swap(&mut self.out.expr_types, &mut record.types);
                let noted = std::mem::take(&mut self.out.notes.query_uses);
                let names: Vec<_> = (record.names.iter())
                    .map(|(id, scheme)| (*id, self.out.def_types.insert(*id, scheme.clone())))
                    .collect();
                let before = self.out.diagnostics.len();
                for arg in (record.args.iter()).chain(record.labeled.iter().map(|(_, arg)| arg)) {
                    self.lambdas_in(arg, reader);
                }
                self.once_from(before);
                for (id, scheme) in names {
                    match scheme {
                        Some(scheme) => self.out.def_types.insert(id, scheme),
                        None => self.out.def_types.remove(&id),
                    };
                }
                record.notes.query_uses = std::mem::replace(&mut self.out.notes.query_uses, noted);
                std::mem::swap(&mut self.out.expr_types, &mut record.types);
            }
            self.out.derive_attrs.insert(id, records);
        }
    }

    fn lambdas_in_item(&mut self, item: &Item, reader: &QueryReader) {
        match &item.kind {
            ItemKind::Let(l) => {
                self.lambdas_in(&l.value, reader);
                if let Some(e) = &l.else_block {
                    self.lambdas_in(e, reader);
                }
            }
            ItemKind::LetRec(bindings) => {
                for b in bindings {
                    self.lambdas_in(&b.value, reader);
                }
            }
            ItemKind::Module { items, .. } | ItemKind::Impl { items, .. } => {
                for item in items {
                    self.lambdas_in_item(item, reader);
                }
            }
            ItemKind::Derive(derive) => {
                for item in &derive.items {
                    self.lambdas_in_item(item, reader);
                }
            }
            // The arguments of attributes are read with the types that have
            // them ([`Checker::lambdas_in_attributes`]).
            ItemKind::Type(_)
            | ItemKind::LetDecl { .. }
            | ItemKind::Trait { .. }
            | ItemKind::Open(_)
            | ItemKind::Include(_) => {}
        }
    }

    /// The function of `reader` that `callee` names, if it names one.
    fn reader_function(&self, callee: &Expr, reader: &QueryReader) -> Option<&'static str> {
        let ExprKind::Var(path) = &callee.kind else {
            return None;
        };
        let id = *self.res.uses.get(&path.last().span)?;
        let def = self.res.def(id);
        if !self.res.stdlib_files.contains(&def.file)
            || self
                .res
                .file_modules
                .get(def.file as usize)
                .map(String::as_str)
                != Some(reader.module())
        {
            return None;
        }
        reader.functions().iter().copied().find(|f| *f == def.name)
    }

    /// Finds the calls of `reader`'s functions in `expr`.
    fn lambdas_in(&mut self, expr: &Expr, reader: &QueryReader) {
        let call = match &expr.kind {
            ExprKind::Call { callee, .. } => Some(callee.as_ref()),
            ExprKind::Pipe { func, .. } => Some(func.as_ref()),
            _ => None,
        };
        if let Some(callee) = call {
            if self.reader_function(callee, reader).is_some() {
                self.read_call(expr, reader);
                return;
            }
        }
        if let ExprKind::Var(_) = &expr.kind {
            if let Some(function) = self.reader_function(expr, reader) {
                self.report(
                    Diagnostic::error(
                        format!("`Query.{function}` must be called directly"),
                        expr.span,
                    )
                    .with_label("used here as a value")
                    .with_help(format!(
                        "call it with its lambda written in the call: `Query.{function}(q, ...)`"
                    )),
                );
            }
            return;
        }
        for child in children(expr) {
            self.lambdas_in(child, reader);
        }
    }

    /// Reads the call `expr` and the chain it ends, runs the reader, and
    /// looks for other calls in what the program computes for it.
    fn read_call(&mut self, expr: &Expr, reader: &QueryReader) {
        let mut build = Build {
            places: Vec::new(),
            scopes: Vec::new(),
        };
        let before = self.errors();
        let node = self.node(expr, &mut build, reader);
        // What stands in the place of something refused is no query either.
        let refused = self.errors() > before;
        let mut reports = Vec::new();
        let read = (reader.read(&node, &mut reports)).filter(|_| !refused);
        for report in reports.iter().filter(|_| !refused) {
            let span = build.places[report.at.0 as usize];
            self.layer_lambda_report(report, span);
        }
        // Calls in the parts the program computes are read on their own.
        let mut outer = Vec::new();
        node.walk(&mut |n| {
            if matches!(n.kind, NodeKind::Outer | NodeKind::Built(_)) {
                outer.push(build.places[n.id.0 as usize]);
            }
        });
        if let Some(read) = read {
            if reports.is_empty() {
                let index = self.out.queries.len();
                self.out.queries.push(QueryInfo {
                    compiled: read.value,
                    places: build.places.clone(),
                });
                let params = (read.params.iter())
                    .map(|taken| (build.places[taken.node.0 as usize], taken.path.clone()))
                    .collect();
                let source = read.source.map(|id| build.places[id.0 as usize]);
                self.out.notes.query_uses.insert(
                    expr.span,
                    QueryUse {
                        query: index,
                        params,
                        source,
                    },
                );
            }
        }
        let spans: HashSet<Span> = outer.into_iter().collect();
        let mut found = Vec::new();
        find_spans(expr, &spans, &mut found);
        for e in found {
            self.lambdas_in(e, reader);
        }
    }

    fn layer_lambda_report(&mut self, report: &Report, span: Span) {
        let mut diagnostic = Diagnostic::error(report.message.clone(), span);
        if !report.label.is_empty() {
            diagnostic = diagnostic.with_label(report.label.clone());
        }
        if !report.help.is_empty() {
            diagnostic = diagnostic.with_help(report.help.clone());
        }
        self.report(diagnostic);
    }

    fn new_node(&mut self, expr: &Expr, kind: NodeKind, build: &mut Build) -> Node {
        let id = NodeId(build.places.len() as u32);
        build.places.push(expr.span);
        let known = self.out.expr_types.get(&expr.span).cloned().or_else(|| {
            // A punned field of a record has the type of its variable.
            let ExprKind::Var(path) = &expr.kind else {
                return None;
            };
            let id = self.res.uses.get(&path.last().span)?;
            self.out.def_types.get(id).map(|s| s.ty.clone())
        });
        let ty = match known {
            Some(ty) => self.seen_shape(&ty),
            None => TypeShape::Unknown,
        };
        Node { id, ty, kind }
    }

    /// The type `ty` as the database has it: an `opaque` alias that this
    /// file sees through is what it stands for.
    fn seen_shape(&mut self, ty: &Type) -> TypeShape {
        let seen = self.seen_through(ty);
        self.type_shape(&seen)
    }

    fn seen_through(&mut self, ty: &Type) -> Type {
        match self.subst.represent(ty) {
            Type::Con(con @ (TyCon::Option | TyCon::Array), args) => {
                Type::Con(con, args.iter().map(|ty| self.seen_through(ty)).collect())
            }
            ty => ty,
        }
    }

    /// Whether `expr` names a parameter of the lambdas around.
    fn names_param(&self, expr: &Expr, build: &Build) -> bool {
        let params: HashSet<DefId> = build.scopes.iter().flatten().copied().collect();
        if params.is_empty() {
            return false;
        }
        let mut found = false;
        uses_in(expr, &mut |span| {
            if let Some(id) = self.res.uses.get(&span) {
                if params.contains(id) {
                    found = true;
                }
            }
        });
        found
    }

    /// Whether `expr` is a call of a reader's function.
    fn is_read_call(&self, expr: &Expr, reader: &QueryReader) -> bool {
        let callee = match &expr.kind {
            ExprKind::Call { callee, .. } => Some(callee.as_ref()),
            ExprKind::Pipe { func, .. } => Some(func.as_ref()),
            _ => None,
        };
        callee.is_some_and(|c| self.reader_function(c, reader).is_some())
    }

    /// Whether `expr` holds a call of a reader's function.
    fn has_read(&self, expr: &Expr, reader: &QueryReader) -> bool {
        self.is_read_call(expr, reader)
            || children(expr).into_iter().any(|c| self.has_read(c, reader))
    }

    /// The node of `expr`.
    fn node(&mut self, expr: &Expr, build: &mut Build, reader: &QueryReader) -> Node {
        let kind = self.node_kind(expr, build, reader);
        let node = self.new_node(expr, NodeKind::Other(""), build);
        Node { kind, ..node }
    }

    fn node_kind(&mut self, expr: &Expr, build: &mut Build, reader: &QueryReader) -> NodeKind {
        // A part that names no parameter is computed by the program, unless
        // it is a literal, a table, or holds a call to read.
        let literal = self.literal(expr);
        if let Some(literal) = literal {
            return NodeKind::Literal(literal);
        }
        if !self.names_param(expr, build) && !self.has_read(expr, reader) {
            if let Some(derived) = self.derived(expr) {
                return derived;
            }
            // A row that names no parameter is one of values that each are
            // computed by the program: `_ => {kind: "user", limit}`.
            let row = !build.scopes.is_empty()
                && matches!(&expr.kind, ExprKind::Record { .. } | ExprKind::Tuple(_));
            // `Some(...)` in a lambda is never `None`, which the query is the
            // quicker for to know (D486).
            let some = is_some_of(expr, |e| {
                !build.scopes.is_empty() || self.literal(e).is_some()
            });
            if !matches!(&expr.kind, ExprKind::Function(_)) && !row && !some {
                return self.outer(expr, reader);
            }
        }
        // A query value the program computes from chains of its own, as
        // `if c { users->Query.filter(...) } else { users }` (T181): those
        // chains are read on their own.
        if !self.names_param(expr, build) && !self.is_read_call(expr, reader) {
            if let built @ NodeKind::Built(_) = self.outer(expr, reader) {
                return built;
            }
        }
        match &expr.kind {
            ExprKind::Var(path) => {
                let Some(id) = self.res.uses.get(&path.last().span).copied() else {
                    return NodeKind::Other("a name");
                };
                for (depth, scope) in build.scopes.iter().rev().enumerate() {
                    if let Some(index) = scope.iter().position(|p| *p == id) {
                        return NodeKind::Param { depth, index };
                    }
                }
                self.outer(expr, reader)
            }
            ExprKind::Field { value, name } => {
                let value = self.node(value, build, reader);
                NodeKind::Field(Box::new(value), name.text.clone())
            }
            ExprKind::Function(function) => self.lambda(expr, function, build, reader),
            ExprKind::Record { spread, fields } => {
                self.record_node(expr, spread.as_deref(), fields, build, reader)
            }
            ExprKind::Tuple(items) => NodeKind::Tuple(
                items
                    .iter()
                    .map(|item| self.node(item, build, reader))
                    .collect(),
            ),
            ExprKind::Unary { op, operand } => {
                let op = match op {
                    UnaryOp::Not => Unary::Not,
                    UnaryOp::Neg => Unary::Neg,
                };
                NodeKind::Unary(op, Box::new(self.node(operand, build, reader)))
            }
            ExprKind::Binary { op, lhs, rhs, .. } => {
                let op = binary(*op);
                let asked = match op {
                    Binary::Eq | Binary::Ne => Some(Trait::Eq),
                    Binary::Lt | Binary::Le | Binary::Gt | Binary::Ge => Some(Trait::Ord),
                    _ => None,
                };
                let compared = self.out.expr_types.get(&lhs.span).cloned();
                let none =
                    |e| matches!(self.literal(e), Some(lambda::Literal::Name(n)) if n == "None");
                let to_none = none(lhs) || none(rhs);
                if let (Some(t), Some(ty)) = (asked, compared) {
                    // `x == None` asks nothing of what a `Some` holds.
                    let option = matches!(self.subst.represent(&ty), Type::Con(TyCon::Option, _));
                    if t != Trait::Eq || !to_none || !option {
                        self.database_compares(&ty, t, expr.span);
                    }
                }
                let (a, b) = (self.node(lhs, build, reader), self.node(rhs, build, reader));
                NodeKind::Binary(op, Box::new(a), Box::new(b))
            }
            ExprKind::Call { callee, args } => self.call_node(callee, None, args, build, reader),
            ExprKind::Pipe { value, func, args } => self.call_node(
                func,
                Some(value),
                args.as_deref().unwrap_or_default(),
                build,
                reader,
            ),
            ExprKind::Constructor(path) => {
                NodeKind::Literal(lambda::Literal::Name(path.last().text.clone()))
            }
            ExprKind::Block(_) => NodeKind::Other("a block"),
            ExprKind::If { .. } => NodeKind::Other("an `if`"),
            ExprKind::Switch { .. } => NodeKind::Other("a `switch`"),
            ExprKind::Template(_) => NodeKind::Other("a template string"),
            ExprKind::Index { .. } => NodeKind::Other("indexing"),
            ExprKind::Array(_) => NodeKind::Other("an array"),
            ExprKind::Try(_) | ExprKind::TryCatch { .. } => NodeKind::Other("`try`"),
            _ => NodeKind::Other("this expression"),
        }
    }

    /// Reports a comparison at `at` of values of type `ty` that would run an
    /// `impl` of `t` in the program: the database has its own, by the
    /// constructors' names and order.
    fn database_compares(&mut self, ty: &Type, t: Trait, at: Span) {
        let Some(own) = self.own_comparison(ty, t, 0) else {
            return;
        };
        let [shown] = self.show(&[&own]).try_into().expect("one");
        let name = t.name();
        self.report(
            Diagnostic::error(
                format!("the `{name}` of `{shown}` cannot be translated to SQL"),
                at,
            )
            .with_label(format!(
                "`{shown}` has an `impl {name}` of its own, which the database cannot run"
            ))
            .with_help(
                "call it on the rows after `Query.all`, or compare another column in the query",
            ),
        );
    }

    /// The type in `ty` whose values are compared by an `impl` of `t`.
    fn own_comparison(&mut self, ty: &Type, t: Trait, depth: usize) -> Option<Type> {
        let ty = self.subst.resolve(ty);
        // As in [`Checker::layout`].
        if depth > 16 {
            return None;
        }
        let inside = match &ty {
            Type::Tuple(items) => items.clone(),
            Type::Con(TyCon::Named(id), args) => {
                if self.subst.builtin_impl(t, &ty).is_some() {
                    return Some(ty);
                }
                match self.out.types.get(id) {
                    Some(decl) if !matches!(decl.body, DeclBody::Variant(_)) => {
                        let map = decl.args_map(args);
                        let held = decl.holds();
                        (held.iter().map(|ty| crate::types::substitute(ty, &map))).collect()
                    }
                    _ => Vec::new(),
                }
            }
            Type::Con(_, args) => args.clone(),
            _ => Vec::new(),
        };
        (inside.iter()).find_map(|ty| self.own_comparison(ty, t, depth + 1))
    }

    /// A part the program computes: [`NodeKind::Built`] when it is a value
    /// of the reader module's own type, `Query.query<'a>` (T181).
    fn outer(&mut self, expr: &Expr, reader: &QueryReader) -> NodeKind {
        let Some(ty) = self.out.expr_types.get(&expr.span).cloned() else {
            return NodeKind::Outer;
        };
        match self.subst.represent(&ty) {
            Type::Con(TyCon::Named(id), args) if args.len() == 1 => {
                let def = self.res.def(id);
                let own = def.name == "query"
                    && self.res.stdlib_files.contains(&def.file)
                    && self
                        .res
                        .file_modules
                        .get(def.file as usize)
                        .map(String::as_str)
                        == Some(reader.module());
                if own {
                    NodeKind::Built(self.layout(&args[0], 0))
                } else {
                    NodeKind::Outer
                }
            }
            _ => NodeKind::Outer,
        }
    }

    /// What a value of `ty` holds, its records and tuples opened up.
    fn layout(&mut self, ty: &Type, depth: usize) -> Layout {
        let ty = self.subst.represent(ty);
        // A type that holds itself is not a row of a query.
        if depth > 16 {
            return Layout::Leaf(TypeShape::Unknown);
        }
        match &ty {
            Type::Tuple(items) => {
                Layout::Tuple(items.iter().map(|t| self.layout(t, depth + 1)).collect())
            }
            Type::Con(TyCon::Option, args) if args.len() == 1 => {
                match self.layout(&args[0], depth + 1) {
                    Layout::Leaf(_) => Layout::Leaf(self.seen_shape(&ty)),
                    inner => Layout::Option(Box::new(inner)),
                }
            }
            Type::Con(TyCon::Named(id), args) => {
                let fields = match self.out.types.get(id) {
                    Some(
                        decl @ crate::types::TypeDecl {
                            body: DeclBody::Record(fs),
                            ..
                        },
                    ) => {
                        let map = decl.args_map(args);
                        let fields: Vec<(String, Type)> = (fs.iter())
                            .map(|f| {
                                let t = crate::types::substitute(&f.ty, &map);
                                let t = if f.optional {
                                    Type::Con(TyCon::Option, vec![t])
                                } else {
                                    t
                                };
                                (f.name.clone(), t)
                            })
                            .collect();
                        Some(fields)
                    }
                    _ => None,
                };
                match fields {
                    Some(fields) if !self.is_date_type(&ty) => Layout::Record(
                        fields
                            .iter()
                            .map(|(name, t)| (name.clone(), self.layout(t, depth + 1)))
                            .collect(),
                    ),
                    _ => Layout::Leaf(self.type_shape(&ty)),
                }
            }
            _ => Layout::Leaf(self.seen_shape(&ty)),
        }
    }

    fn is_date_type(&mut self, ty: &Type) -> bool {
        self.type_shape(ty) == TypeShape::Date
    }

    /// The value a derive added that `expr` names, as `users`.
    fn derived(&mut self, expr: &Expr) -> Option<NodeKind> {
        let ExprKind::Var(path) = &expr.kind else {
            return None;
        };
        let id = self.res.uses.get(&path.last().span)?;
        let (ty, _) = self.out.derived_values.get(id)?.clone();
        Some(NodeKind::Derived {
            of: self.res.def(ty).name.clone(),
            table: self.out.tables.get(&ty).cloned().map(Box::new),
        })
    }

    fn literal(&self, expr: &Expr) -> Option<lambda::Literal> {
        Some(match &expr.kind {
            ExprKind::Int { digits, .. } => {
                lambda::Literal::Int(crate::literal::int_magnitude(digits)??.try_into().ok()?)
            }
            ExprKind::Float { digits, .. } => {
                lambda::Literal::Float(digits.replace('_', "").parse().ok()?)
            }
            // A negative number is one literal.
            ExprKind::Unary {
                op: UnaryOp::Neg,
                operand,
            } => match self.literal(operand)? {
                lambda::Literal::Int(n) => lambda::Literal::Int(-n),
                lambda::Literal::Float(x) => lambda::Literal::Float(-x),
                _ => return None,
            },
            ExprKind::String(s) => lambda::Literal::String(s.clone()),
            ExprKind::Bool(b) => lambda::Literal::Bool(*b),
            ExprKind::Constructor(path) => lambda::Literal::Name(path.last().text.clone()),
            _ => return None,
        })
    }

    fn lambda(
        &mut self,
        expr: &Expr,
        function: &Function,
        build: &mut Build,
        reader: &QueryReader,
    ) -> NodeKind {
        let types = match self.out.expr_types.get(&expr.span).cloned() {
            Some(ty) => match self.subst.resolve(&ty) {
                Type::Fun(params, _) => params.into_iter().map(|p| p.ty).collect(),
                _ => Vec::new(),
            },
            None => Vec::new(),
        };
        let mut ids = Vec::new();
        let mut params = Vec::new();
        for (i, param) in function.params.iter().enumerate() {
            let ParamKind::Positional { pattern, .. } = &param.kind else {
                return NodeKind::Other("a lambda with a labeled parameter");
            };
            let (name, id) = match &pattern.kind {
                PatternKind::Var(name) => match self.res.bindings.get(&name.span) {
                    Some(id) => (name.text.clone(), *id),
                    None => return NodeKind::Other("a lambda"),
                },
                // `_ => row`: a parameter nothing names.
                PatternKind::Wildcard => ("_".to_string(), DefId(u32::MAX)),
                _ => return NodeKind::Other(crate::query::lambdas::TAKEN_APART),
            };
            ids.push(id);
            let ty = match types.get(i) {
                Some(ty) => self.seen_shape(ty),
                None => TypeShape::Unknown,
            };
            params.push((name, ty));
        }
        if let Some((at, word)) = leaves(&function.body) {
            self.report(
                Diagnostic::error(format!("`{word}` in the lambda of a query"), at)
                    .with_label("nothing runs this lambda, so there is nothing to leave")
                    .with_help(format!(
                        "it is translated to SQL; use `{word}` before the query, and name the \
                         value it gives in the lambda"
                    )),
            );
            return NodeKind::Other("a lambda that leaves early");
        }
        build.scopes.push(ids);
        let body = self.node(&function.body, build, reader);
        build.scopes.pop();
        NodeKind::Lambda(Box::new(Lambda { params, body }))
    }

    /// A record literal, with its fields in the order its type declares
    /// them: one left out is `None` when it is optional, or the field of
    /// the record after `...` (`{...u, name: "Bo"}`, T182). An optional
    /// field given an `option` (`name: ?nick`) is that `option`.
    fn record_node(
        &mut self,
        expr: &Expr,
        spread: Option<&Expr>,
        fields: &[RecordField],
        build: &mut Build,
        reader: &QueryReader,
    ) -> NodeKind {
        // The fields in the order the record's type declares them.
        let declared: Vec<(String, bool, Type)> = match self.out.expr_types.get(&expr.span).cloned()
        {
            Some(ty) => match self.subst.represent(&ty) {
                Type::Con(TyCon::Named(id), args) => match self.out.types.get(&id) {
                    Some(
                        decl @ crate::types::TypeDecl {
                            body: DeclBody::Record(fs),
                            ..
                        },
                    ) => {
                        let map = decl.args_map(&args);
                        (fs.iter())
                            .map(|f| {
                                (
                                    f.name.clone(),
                                    f.optional,
                                    crate::types::substitute(&f.ty, &map),
                                )
                            })
                            .collect()
                    }
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            },
            None => Vec::new(),
        };
        let base = spread.map(|s| self.node(s, build, reader));
        let mut out = Vec::new();
        for (name, optional, field_ty) in &declared {
            match fields.iter().find(|f| &f.name.text == name) {
                Some(field) => {
                    let node = match &field.value {
                        Some(value) => self.node(value, build, reader),
                        None => {
                            // Punned: `{name}` is `{name: name}`.
                            let var = Expr {
                                kind: ExprKind::Var(Path {
                                    segments: vec![field.name.clone()],
                                    span: field.name.span,
                                }),
                                span: field.name.span,
                            };
                            self.node(&var, build, reader)
                        }
                    };
                    // An optional field holds its value in a `Some`, which
                    // counts where that value is an `option` too.
                    let held =
                        matches!(self.subst.represent(field_ty), Type::Con(TyCon::Option, _));
                    let node = if *optional && !field.optional && held {
                        let id = NodeId(build.places.len() as u32);
                        build.places.push(field.span);
                        let ty = Type::Con(TyCon::Option, vec![field_ty.clone()]);
                        let kind = NodeKind::Constructor {
                            name: "Some".to_string(),
                            args: vec![node],
                        };
                        let ty = self.seen_shape(&ty);
                        Node { id, ty, kind }
                    } else {
                        node
                    };
                    out.push((name.clone(), node));
                }
                None => {
                    let full = if *optional {
                        Type::Con(TyCon::Option, vec![field_ty.clone()])
                    } else {
                        field_ty.clone()
                    };
                    if let (Some(base), Some(spread)) = (&base, spread) {
                        // The field of the record after `...`.
                        let id = NodeId(build.places.len() as u32);
                        build.places.push(spread.span);
                        let ty = self.seen_shape(&full);
                        let kind = NodeKind::Field(Box::new(base.clone()), name.clone());
                        out.push((name.clone(), Node { id, ty, kind }));
                        continue;
                    }
                    // An optional field left out is `None`.
                    let id = NodeId(build.places.len() as u32);
                    build.places.push(expr.span);
                    let (ty, kind) = if *optional {
                        let ty = Type::Con(TyCon::Option, vec![field_ty.clone()]);
                        let none = lambda::Literal::Name("None".to_string());
                        (self.seen_shape(&ty), NodeKind::Literal(none))
                    } else {
                        (TypeShape::Unknown, NodeKind::Other("a field left out"))
                    };
                    out.push((name.clone(), Node { id, ty, kind }));
                }
            }
        }
        NodeKind::Record(out)
    }

    fn call_node(
        &mut self,
        callee: &Expr,
        piped: Option<&Expr>,
        args: &[Arg],
        build: &mut Build,
        reader: &QueryReader,
    ) -> NodeKind {
        if let Some(function) = self.reader_function(callee, reader) {
            // With `_` or `...` nothing would read what it is called with.
            let missing = (args.iter()).find(|arg| !matches!(arg.kind, ArgKind::Positional(_)));
            if let Some(arg) = missing {
                self.report(
                    Diagnostic::error(
                        format!("`Query.{function}` must be called with its arguments in order"),
                        arg.span,
                    )
                    .with_label("an argument left out")
                    .with_help(
                        "write each argument in its place, or put the call in a function that takes \
                         the one left out",
                    ),
                );
                return NodeKind::Other("a call with an argument left out");
            }
        }
        let mut values: Vec<&Expr> = piped.into_iter().collect();
        for arg in args {
            match &arg.kind {
                ArgKind::Positional(value) => values.push(value),
                _ => return NodeKind::Other("a call with a labeled argument"),
            }
        }
        if let ExprKind::Constructor(path) = &callee.kind {
            return NodeKind::Constructor {
                name: path.last().text.clone(),
                args: values.iter().map(|v| self.node(v, build, reader)).collect(),
            };
        }
        if let Some(function) = self.reader_function(callee, reader) {
            if let ("sortBy", Some(key)) = (function, values.get(1)) {
                let ty = self.out.expr_types.get(&key.span).cloned();
                if let Some(Type::Fun(_, ty)) = ty.map(|ty| self.subst.resolve(&ty)) {
                    self.database_compares(&ty, Trait::Ord, key.span);
                }
            }
            let args = values.iter().map(|v| self.node(v, build, reader)).collect();
            return NodeKind::Read { function, args };
        }
        let ExprKind::Var(path) = &callee.kind else {
            return NodeKind::Other("a call of a function value");
        };
        let written: Vec<&str> = path.segments.iter().map(|s| s.text.as_str()).collect();
        let (function, stdlib) = match self.res.uses.get(&path.last().span) {
            Some(&id) => {
                let def = self.res.def(id);
                if self.res.stdlib_files.contains(&def.file) {
                    let module = self.res.file_modules[def.file as usize].clone();
                    (format!("{module}.{}", def.name), true)
                } else {
                    (written.join("."), false)
                }
            }
            None => (written.join("."), false),
        };
        NodeKind::Call {
            function,
            stdlib,
            args: values.iter().map(|v| self.node(v, build, reader)).collect(),
        }
    }
}

/// The first `return` or `try` that would leave the lambda with this body,
/// and not a function inside it.
fn leaves(body: &Expr) -> Option<(Span, &'static str)> {
    match &body.kind {
        ExprKind::Return(_) => Some((body.span, "return")),
        ExprKind::Try(_) => Some((body.span, "try")),
        ExprKind::Function(_) => None,
        _ => children(body).into_iter().find_map(leaves),
    }
}

/// `Some(literal)`.
fn is_some_of(expr: &Expr, is: impl Fn(&Expr) -> bool) -> bool {
    match &expr.kind {
        ExprKind::Call { callee, args } => {
            matches!(&callee.kind, ExprKind::Constructor(p) if p.last().text == "Some")
                && args.len() == 1
                && matches!(&args[0].kind, ArgKind::Positional(v) if is(v))
        }
        _ => false,
    }
}

fn binary(op: BinaryOp) -> Binary {
    match op {
        BinaryOp::Add => Binary::Add,
        BinaryOp::Sub => Binary::Sub,
        BinaryOp::Mul => Binary::Mul,
        BinaryOp::Div => Binary::Div,
        BinaryOp::Rem => Binary::Rem,
        BinaryOp::Eq => Binary::Eq,
        BinaryOp::NotEq => Binary::Ne,
        BinaryOp::Lt => Binary::Lt,
        BinaryOp::LtEq => Binary::Le,
        BinaryOp::Gt => Binary::Gt,
        BinaryOp::GtEq => Binary::Ge,
        BinaryOp::And => Binary::And,
        BinaryOp::Or => Binary::Or,
        other => Binary::Other(other.as_str()),
    }
}

/// The spans of the names `expr` uses: each variable, and each punned
/// field of a record.
fn uses_in(expr: &Expr, f: &mut dyn FnMut(Span)) {
    match &expr.kind {
        ExprKind::Var(path) => f(path.last().span),
        ExprKind::Record { fields, .. } => {
            for field in fields.iter().filter(|field| field.value.is_none()) {
                f(field.name.span);
            }
        }
        _ => {}
    }
    for child in children(expr) {
        uses_in(child, f);
    }
}

/// The expressions in `expr` whose spans are in `spans`, outermost.
fn find_spans<'e>(expr: &'e Expr, spans: &HashSet<Span>, out: &mut Vec<&'e Expr>) {
    if spans.contains(&expr.span) {
        out.push(expr);
        return;
    }
    for child in children(expr) {
        find_spans(child, spans, out);
    }
}

/// The expressions directly inside `expr`.
pub fn children(expr: &Expr) -> Vec<&Expr> {
    let mut out = Vec::new();
    match &expr.kind {
        ExprKind::Template(parts) => {
            for part in parts {
                if let TemplatePart::Expr(e) = part {
                    out.push(e);
                }
            }
        }
        ExprKind::Block(body) => stmt_exprs(body, &mut out),
        ExprKind::Record { spread, fields } => {
            out.extend(spread.as_deref());
            out.extend(fields.iter().filter_map(|f| f.value.as_ref()));
        }
        ExprKind::Function(function) => out.extend(function.runs()),
        ExprKind::Tuple(items) | ExprKind::Array(items) => out.extend(items),
        ExprKind::Call { callee, args: a } => {
            out.push(callee);
            arg_exprs(a, &mut out);
        }
        ExprKind::Field { value, .. } => out.push(value),
        ExprKind::Index { value, index } => {
            out.push(value);
            out.push(index);
        }
        ExprKind::Pipe {
            value,
            func,
            args: a,
        } => {
            out.push(value);
            out.push(func);
            if let Some(a) = a {
                arg_exprs(a, &mut out);
            }
        }
        ExprKind::Try(e) | ExprKind::Unary { operand: e, .. } => out.push(e),
        ExprKind::Binary { lhs, rhs, .. } => {
            out.push(lhs);
            out.push(rhs);
        }
        ExprKind::Assign { target, value } => {
            out.push(target);
            out.push(value);
        }
        ExprKind::If {
            cond,
            then_block,
            else_branch,
        } => {
            out.push(cond);
            out.push(then_block);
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
                ForIter::Range { start, end, .. } => {
                    out.push(start);
                    out.push(end);
                }
                ForIter::Each(e) => out.push(e),
            }
            out.push(body);
        }
        ExprKind::While { cond, body } => {
            out.push(cond);
            out.push(body);
        }
        ExprKind::Return(e) => out.extend(e.as_deref()),
        _ => {}
    }
    out
}

fn stmt_exprs<'e>(stmts: &'e [Stmt], out: &mut Vec<&'e Expr>) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Let(l) => {
                out.push(&l.value);
                if let Some(e) = &l.else_block {
                    out.push(e);
                }
            }
            StmtKind::LetRec(bindings) => out.extend(bindings.iter().map(|b| &b.value)),
            StmtKind::Expr(e) => out.push(e),
            StmtKind::Open(_) => {}
        }
    }
}

fn arg_exprs<'e>(args: &'e [Arg], out: &mut Vec<&'e Expr>) {
    for arg in args {
        match &arg.kind {
            ArgKind::Positional(e) => out.push(e),
            ArgKind::Labeled { value: Some(e), .. } => out.push(e),
            _ => {}
        }
    }
}
