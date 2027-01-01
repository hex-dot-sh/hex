//! The reader of the lambdas of `Query` (tier 4 of the reflection layer,
//! D150; T180): a chain of `Query.*` calls, read as a tree by the layer,
//! becomes a [`Query`] without a dialect, or reports at the expression it
//! cannot translate.
//!
//! - A chain starts at a table (`users`) and goes on with `filter`,
//!   `sortBy`, `take`, `skip` and `map`, and may end with `count` or
//!   `exists`.
//! - Rows are written (T182) by `Query.insert(table, row)`, whose row is
//!   one value whose fields are the parameters, and by `update` and
//!   `delete` at the end of a chain of filters on a table. Each gives back
//!   the rows it wrote (`returning`), except when run by `Query.run`.
//! - Each lambda is translated with its parameter standing for the row so
//!   far ([`Row`]): after `map`, the row is what the lambda built, so a
//!   later `filter` reads the expressions `map` wrote.
//! - What cannot be added to the select so far without changing what it
//!   means (a `filter` or a `sortBy` after `take`) puts that select inside
//!   a new one ([`wrap`]), which sorts as the inner one did.
//! - `Query.find` in the lambda of `map` joins its table to the select
//!   (T181): by its key, so at most one row is found, with `inner join`
//!   when a required column references that key, so one always is.
//! - A chain may start from a query the program built, a value (T181):
//!   that query is a select inside this one, put in when it runs, whose
//!   columns are named by the paths of its row and numbered in its order
//!   ([`RANK`]).
//! - A value from outside the lambdas is a parameter, never text in the
//!   SQL; a literal is written in the SQL.
//! - Hex's meaning is kept: `==` on an `option` holds for two `None`s,
//!   `None` sorts and compares before any `Some`, strings by bytes, a
//!   variant by the order of its constructors.

use super::table::{Column, ColumnKind, Generated, Table};
use super::tree::*;
use crate::reflect::lambda::{
    self, Binary, Lambda, Layout, Node, NodeId, NodeKind, Read, Reader, Report, Taken, Unary,
};
use crate::reflect::TypeShape;

/// What the layer calls a lambda whose parameter is a pattern.
pub const TAKEN_APART: &str = "a lambda whose parameter is a pattern";

/// The functions of `Query` whose calls are read as trees.
pub const FUNCTIONS: &[&str] = &[
    "filter", "sortBy", "take", "skip", "map", "count", "exists", "find", "insert", "update",
    "delete",
];

/// How many arguments `function` of [`FUNCTIONS`] takes.
fn arity(function: &str) -> usize {
    match function {
        "count" | "exists" | "delete" => 1,
        "sortBy" => 3,
        _ => 2,
    }
}

/// The functions that end a chain: what they give is not a query of rows
/// another can go on from.
const LAST: &[&str] = &["count", "exists", "insert", "update", "delete"];

/// A chain of `Query.*` calls, ready for the dialects: its rows, the same
/// query for `Query.first` (at most one row), and for `Query.run`, which
/// needs no rows back (T182).
#[derive(Clone, Debug, PartialEq)]
pub struct Compiled {
    pub rows: Query,
    pub first: Query,
    pub run: Query,
}

impl Compiled {
    /// A chain's query, with `first`, the same at most one row; `run`
    /// writes without giving the rows back.
    pub fn of(rows: Query, first: Query) -> Compiled {
        let run = match &rows {
            Query::Write(write) => Query::Write(Write {
                returning: None,
                ..write.clone()
            }),
            other => other.clone(),
        };
        Compiled { rows, first, run }
    }
}

pub struct QueryReader;

impl Reader for QueryReader {
    type Output = Compiled;

    fn module(&self) -> &'static str {
        "Query"
    }

    fn functions(&self) -> &'static [&'static str] {
        FUNCTIONS
    }

    fn read(&self, call: &Node, reports: &mut Vec<Report>) -> Option<Read<Compiled>> {
        // A call that lacks an argument is an error of its type already.
        let mut lacks = false;
        call.walk(&mut |n| {
            if let NodeKind::Read { function, args } = &n.kind {
                lacks |= args.len() < arity(function);
            }
        });
        if lacks {
            return None;
        }
        let mut cx = Cx {
            reports,
            params: Vec::new(),
            names: 0,
            source: None,
            joining: None,
            joins: 0,
        };
        let mut rows = cx.query(call)?;
        let params = used(&mut rows, std::mem::take(&mut cx.params));
        let first = match &rows {
            Query::Rows(select) => {
                Query::Rows(cx.take(select.clone(), Expr::Literal(Literal::Int(1))))
            }
            other => other.clone(),
        };
        Some(Read {
            value: Compiled::of(rows, first),
            params,
            source: cx.source,
        })
    }
}

/// Those of `params` that `query` has, numbered again in it. A value in a
/// part that is left out, as a field a later `map` drops, or the row of a
/// `count`, is no parameter of the statement, and a database refuses more
/// values than a statement has.
fn used(query: &mut Query, params: Vec<Taken>) -> Vec<Taken> {
    let mut number = vec![None; params.len()];
    query.each_param(&mut |i| number[*i] = Some(0));
    for (n, used) in number.iter_mut().flatten().enumerate() {
        *used = n;
    }
    query.each_param(&mut |i| *i = number[*i].expect("a parameter seen before"));
    (params.into_iter().zip(number))
        .filter_map(|(taken, number)| number.map(|_| taken))
        .collect()
}

struct Cx<'r> {
    reports: &'r mut Vec<Report>,
    /// The values that are the parameters, in order.
    params: Vec<Taken>,
    /// How many selects were put inside another, for their names.
    names: usize,
    /// The query value the chain starts from (T181).
    source: Option<NodeId>,
    /// While the lambda of a `map` is read: the joins `Query.find` adds.
    joining: Option<Joining>,
    /// How many tables were joined, for their names.
    joins: usize,
}

/// The joins of the select a `map` builds (T181).
struct Joining {
    /// The table the select reads, when its columns are that table's,
    /// to know which of them reference another.
    table: Option<Table>,
    joins: Vec<Join>,
}

/// Why a translation stopped: it was reported.
struct Failed;

type Out<T> = Result<T, Failed>;

/// The help of an expression the database cannot run.
const AFTER_ALL: &str = "call it on the rows `Query.all` returns, after the query has run";

impl Cx<'_> {
    fn report(&mut self, report: Report) -> Failed {
        self.reports.push(report);
        Failed
    }

    /// The query of a chain of calls.
    fn query(&mut self, node: &Node) -> Option<Query> {
        let NodeKind::Read { function, args } = &node.kind else {
            return None;
        };
        let made = match *function {
            "count" => self.select(&args[0]).map(|select| {
                let mut select = rowless(select);
                // Which rows there are depends on the order only when some
                // are left out.
                if select.limit.is_none() && select.offset.is_none() {
                    select.order.clear();
                }
                Query::Count(select)
            }),
            "exists" => self.select(&args[0]).map(|s| Query::Exists(rowless(s))),
            "insert" => self.insert(args),
            "update" | "delete" => self.change(node, function, args),
            _ => self.select(node).map(Query::Rows),
        };
        made.ok()
    }

    /// The select a node of a chain stands for.
    fn select(&mut self, node: &Node) -> Out<Select> {
        match &node.kind {
            NodeKind::Derived {
                table: Some(table), ..
            } => Ok(table_select(table)),
            NodeKind::Read { function, args } => self.step(node, function, args),
            NodeKind::Built(layout) => self.built(node, layout),
            _ => Err(self.report(
                Report::new(node.id, "this is not a query", "not a table or a query")
                    .help("start from the table of a record with `@deriving(Query.Table)`"),
            )),
        }
    }

    /// The select of the query of a value the program built (T181): a
    /// select inside, put in when the query runs, whose columns are named
    /// by the paths of the row's leaves, sorted as it is sorted.
    fn built(&mut self, node: &Node, layout: &Layout) -> Out<Select> {
        let row = self.layout_row(node, layout)?;
        self.source = Some(node.id);
        self.names += 1;
        let row = row.map_leaves(&mut |path, _| Expr::Column(path.to_string()));
        Ok(Select {
            from: From::Value(format!("q{}", self.names)),
            joins: Vec::new(),
            row,
            hidden: Vec::new(),
            filters: Vec::new(),
            order: vec![Order {
                expr: Expr::Column(RANK.to_string()),
                desc: false,
                nullable: false,
                bytes: false,
                truth: false,
            }],
            limit: None,
            offset: None,
        })
    }

    /// The row of a value of `layout`, with no expressions yet.
    fn layout_row(&mut self, node: &Node, layout: &Layout) -> Out<Row> {
        Ok(match layout {
            Layout::Leaf(shape) => match kind_of(shape) {
                Some(kind) => Row::Leaf(Expr::Null, kind),
                None => {
                    return Err(self.report(Report::new(
                        node.id,
                        format!("a query of `{}` cannot be built on", shape.shown()),
                        "not a row a query gives",
                    )))
                }
            },
            Layout::Record(fields) => {
                let mut out = Vec::new();
                for (name, field) in fields {
                    out.push((name.clone(), self.layout_row(node, field)?));
                }
                Row::Record(out)
            }
            Layout::Tuple(items) => {
                let mut out = Vec::new();
                for item in items {
                    out.push(self.layout_row(node, item)?);
                }
                Row::Tuple(out)
            }
            Layout::Option(inner) => Row::Optional {
                present: Expr::Null,
                kind: Kind {
                    base: Base::Int,
                    nullable: true,
                },
                row: Box::new(self.layout_row(node, inner)?),
            },
        })
    }

    /// `table->Query.find(f)` in the lambda of a `map` (T181): `table`
    /// joined to the select by the key `f` compares, the row it finds or
    /// `None`.
    fn find(&mut self, scope: &Scope, args: &[Node]) -> Out<Row> {
        let NodeKind::Derived {
            table: Some(table), ..
        } = &args[0].kind
        else {
            return Err(self.report(
                Report::new(
                    args[0].id,
                    "`Query.find` looks a row up in a table",
                    "not a table",
                )
                .help(
                    "write the table's value, as in `users->Query.find(u => u.id == o.userId)`; \
                     to choose among rows, filter them in another query",
                ),
            ));
        };
        let table = (**table).clone();
        let lambda = self.lambda(&args[1])?;
        // A name of its own beside the table the select reads.
        let from = self.joining.as_ref().and_then(|j| j.table.as_ref());
        let from = from.map(|t| t.name.clone()).unwrap_or_default();
        let alias = loop {
            self.joins += 1;
            let alias = format!("j{}", self.joins);
            if !alias.eq_ignore_ascii_case(&from) {
                break alias;
            }
        };
        let found = table_select(&table).row.map_leaves(&mut |_, e| match e {
            Expr::Column(column) => Expr::Joined {
                alias: alias.clone(),
                column: column.clone(),
            },
            other => other.clone(),
        });
        let mut rows = scope.rows.clone();
        rows.push(found.clone());
        let inner = Scope {
            rows,
            body: &lambda.body,
        };
        let body = &lambda.body;
        let NodeKind::Binary(Binary::Eq, a, b) = &body.kind else {
            return Err(self.report(not_by_key(body.id, &table, &lambda.params)));
        };
        let (left, lk) = self.leaf(&inner, a)?;
        let (right, rk) = self.leaf(&inner, b)?;
        let own = |e: &Expr| match e {
            Expr::Joined { alias: a, column } if *a == alias => Some(column.clone()),
            _ => None,
        };
        let (key, other, ok) = match (own(&left), own(&right)) {
            (Some(key), None) if !mentions(&right, &alias) => (key, right, rk),
            (None, Some(key)) if !mentions(&left, &alias) => (key, left, lk),
            _ => return Err(self.report(not_by_key(body.id, &table, &lambda.params))),
        };
        let column = (table.columns.iter())
            .find(|c| c.name == key)
            .cloned()
            .ok_or(Failed)?;
        if !column.primary && !column.unique {
            return Err(self.report(
                Report::new(
                    body.id,
                    format!(
                        "`{}` is not a key of `{}`, so more than one row may match",
                        column.field, table.name
                    ),
                    "not the primary key or a `@unique` column",
                )
                .help(format!(
                    "look a row up by the primary key or a `@unique` column of `{}`; \
                     for all the rows that match, run another query with `Query.filter`",
                    table.name
                )),
            ));
        }
        if column.nullable {
            return Err(self.report(
                Report::new(
                    body.id,
                    format!(
                        "`{}` is optional, so more than one row of `{}` may hold `None`",
                        column.field, table.name
                    ),
                    "a key that may be NULL",
                )
                .help(
                    "look a row up by the primary key, or by a `@unique` column that is \
                     not optional",
                ),
            ));
        }
        // A required column that references the key: the row is always
        // there, as the database keeps it.
        let always = match (&other, self.joining.as_ref().and_then(|j| j.table.as_ref())) {
            (Expr::Column(name), Some(from)) => from.columns.iter().any(|c| {
                c.name == *name
                    && !c.nullable
                    && c.references
                        .as_ref()
                        .is_some_and(|r| r.table == table.name && r.column == key)
            }),
            _ => false,
        };
        let kind = Kind {
            base: base_of(&column.kind),
            nullable: false,
        };
        let present = Expr::Joined {
            alias: alias.clone(),
            column: key,
        };
        let (on_key, on_other) = match (&kind.base, &ok.base, &other) {
            // The key as it is, so that its index finds the row. What a
            // literal is, is known now.
            (Base::Uuid, Base::String, e)
                if !matches!(e, Expr::Param(..) | Expr::Literal(_) | Expr::Null) =>
            {
                (present.clone(), Expr::AsUuid(Box::new(other.clone())))
            }
            _ => same_type(&present, &kind, &other, &ok),
        };
        let joining = self.joining.as_mut().ok_or(Failed)?;
        joining.joins.push(Join {
            inner: always,
            table: table.name.clone(),
            alias,
            on: Expr::Binary(BinaryOp::Eq, Box::new(on_key), Box::new(on_other)),
        });
        Ok(Row::Optional {
            present,
            kind: Kind {
                nullable: true,
                ..kind
            },
            row: Box::new(found),
        })
    }

    fn step(&mut self, node: &Node, function: &str, args: &[Node]) -> Out<Select> {
        if matches!(function, "count" | "exists") {
            return Err(self.report(
                Report::new(
                    node.id,
                    format!("`Query.{function}` gives one row, and nothing can follow it"),
                    "used as the start of another query",
                )
                .help(format!(
                    "run it with `Query.first`, or write `Query.{function}` last"
                )),
            ));
        }
        if LAST.contains(&function) {
            return Err(self.report(
                Report::new(
                    node.id,
                    format!("`Query.{function}` writes rows, and nothing can follow it"),
                    "used as the start of another query",
                )
                .help(format!(
                    "run it with `Query.all`, `Query.first` or `Query.run`, and work on the rows \
                     it gives back after it has run; `Query.{function}` comes last"
                )),
            ));
        }
        if function == "find" {
            return Err(self.report(find_outside_map(node.id)));
        }
        let source = self.select(&args[0])?;
        match function {
            "filter" => {
                let mut select = self.unlimited(source);
                let lambda = self.lambda(&args[1])?;
                let cond = self.with_row(lambda, &select.row, |cx, body| cx.condition(body))?;
                select.filters.push(cond);
                Ok(select)
            }
            "sortBy" => {
                let mut select = self.unlimited(source);
                let desc = self.direction(&args[2])?;
                let lambda = self.lambda(&args[1])?;
                let key = self.with_row(lambda, &select.row, |cx, body| cx.row(body))?;
                if key.has_optional() {
                    return Err(self.report(maybe_missing(lambda.body.id)));
                }
                let mut keys = Vec::new();
                for (_, expr, kind) in key.leaves() {
                    let key = order_by(expr.clone(), kind, desc);
                    // A value written in the query sorts nothing, and a
                    // number in `order by` is the place of a column.
                    if !key.expr.is_literal() {
                        keys.push(key);
                    }
                }
                keys.extend(select.order);
                select.order = keys;
                Ok(select)
            }
            "take" => {
                let n = self.count(&args[1])?;
                Ok(self.take(source, n))
            }
            "skip" => {
                let n = self.count(&args[1])?;
                let mut select = if source.limit.is_some() || source.offset.is_some() {
                    self.wrap(source)
                } else {
                    source
                };
                select.offset = Some(n);
                Ok(select)
            }
            "map" => {
                let mut select = source;
                let lambda = self.lambda(&args[1])?;
                // The columns of a table, which `Query.find` may join on.
                let table = match &select.from {
                    From::Table(_) => table_of(&args[0]).cloned(),
                    _ => None,
                };
                let before = self.joining.replace(Joining {
                    table,
                    joins: Vec::new(),
                });
                let row = self.with_row(lambda, &select.row, |cx, body| cx.row(body));
                let joining = std::mem::replace(&mut self.joining, before);
                select.row = row?;
                select
                    .joins
                    .extend(joining.map(|j| j.joins).unwrap_or_default());
                Ok(select)
            }
            _ => Err(self.report(Report::new(
                node.id,
                format!("`Query.{function}` is not translated"),
                "not a function of a query",
            ))),
        }
    }

    /// `source` with at most `n` rows.
    fn take(&mut self, source: Select, n: Expr) -> Select {
        let mut select = if source.limit.is_some() {
            self.wrap(source)
        } else {
            source
        };
        select.limit = Some(n);
        select
    }

    /// `select`, or a select around it when it has a limit or an offset,
    /// so that a filter or a sort added next applies to its rows.
    fn unlimited(&mut self, select: Select) -> Select {
        if select.limit.is_some() || select.offset.is_some() {
            self.wrap(select)
        } else {
            select
        }
    }

    /// A select of the rows of `inner`, sorted as `inner` was: its leaves
    /// and its sort keys become columns of `inner`, named by their path.
    fn wrap(&mut self, mut inner: Select) -> Select {
        self.names += 1;
        let name = format!("q{}", self.names);
        let row = inner
            .row
            .map_leaves(&mut |path, _| Expr::Column(path.to_string()));
        let mut hidden = Vec::new();
        let order = inner
            .order
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let alias = sort_key(i);
                hidden.push((o.expr.clone(), alias.clone()));
                Order {
                    expr: Expr::Column(alias),
                    ..o.clone()
                }
            })
            .collect();
        inner.hidden = hidden;
        Select {
            from: From::Select(Box::new(inner), name),
            joins: Vec::new(),
            row,
            hidden: Vec::new(),
            filters: Vec::new(),
            order,
            limit: None,
            offset: None,
        }
    }

    fn lambda<'n>(&mut self, node: &'n Node) -> Out<&'n Lambda> {
        match &node.kind {
            NodeKind::Lambda(lambda) => Ok(lambda),
            NodeKind::Other(TAKEN_APART) => Err(self.report(
                Report::new(
                    node.id,
                    "this lambda takes its row apart, which has no SQL",
                    "a pattern for the row",
                )
                .help(
                    "name the row and read its fields, as in `Query.filter(u => u.age > 18)`; \
                     the parts of a tuple have no names, so give a record in `Query.map`",
                ),
            )),
            _ => Err(self.report(
                Report::new(
                    node.id,
                    "this function is not written here",
                    "a function value",
                )
                .help(
                    "write the lambda in the call, as in `Query.filter(u => u.age > 18)`: \
                         only a lambda written there can be translated to SQL",
                ),
            )),
        }
    }

    /// `f` on the body of `lambda`, whose parameter is `row`.
    fn with_row<T>(
        &mut self,
        lambda: &Lambda,
        row: &Row,
        f: impl FnOnce(&mut Cx, &Scope) -> Out<T>,
    ) -> Out<T> {
        let scope = Scope {
            rows: vec![row.clone()],
            body: &lambda.body,
        };
        f(self, &scope)
    }

    /// `Asc` or `Desc`: whether it is `Desc`.
    fn direction(&mut self, node: &Node) -> Out<bool> {
        match &node.kind {
            NodeKind::Literal(lambda::Literal::Name(name)) if name == "Desc" => Ok(true),
            NodeKind::Literal(lambda::Literal::Name(name)) if name == "Asc" => Ok(false),
            _ => Err(self.report(
                Report::new(
                    node.id,
                    "the direction is not written here",
                    "not `Query.Asc` or `Query.Desc`",
                )
                .help("write `Query.Asc` or `Query.Desc` in the call"),
            )),
        }
    }

    /// The number of `take` or `skip`: a literal, never below zero, or a
    /// parameter, kept from going below zero by the database.
    fn count(&mut self, node: &Node) -> Out<Expr> {
        match &node.kind {
            NodeKind::Literal(lambda::Literal::Int(n)) => {
                Ok(Expr::Literal(Literal::Int((*n).max(0))))
            }
            NodeKind::Outer => Ok(Expr::AtLeastZero(Box::new(self.param(node, Base::Int)))),
            _ => Err(self.report(Report::new(
                node.id,
                "this number cannot be a parameter",
                "not a number from outside",
            ))),
        }
    }

    fn param(&mut self, node: &Node, base: Base) -> Expr {
        self.param_at(node, Vec::new(), base)
    }

    /// The parameter of the field `path` of the value of `node`.
    fn param_at(&mut self, node: &Node, path: Vec<String>, base: Base) -> Expr {
        let index = self.params.len();
        self.params.push(Taken {
            node: node.id,
            path,
        });
        Expr::Param(index, base)
    }

    /// `Query.insert(table, row)`: one row, whose fields the program gives
    /// as parameters, one a column (T182). A column the database always
    /// numbers is not in the row's type (D181); one it fills in otherwise
    /// takes its default when the field is `None`.
    fn insert(&mut self, args: &[Node]) -> Out<Query> {
        let NodeKind::Derived {
            table: Some(table), ..
        } = &args[0].kind
        else {
            return Err(self.report(
                Report::new(args[0].id, "rows are inserted into a table", "not a table")
                    .help("name the table's value, as in `Query.insert(users, row)`"),
            ));
        };
        let row = &args[1];
        if row.kind != NodeKind::Outer {
            return Err(self.report(Report::new(
                row.id,
                "this row cannot be inserted",
                "it holds a query",
            )));
        }
        let mut columns = Vec::new();
        for column in &table.columns {
            if column.generated == Some(Generated::Identity) {
                continue;
            }
            let base = base_of(&column.kind);
            let value = self.param_at(row, vec![column.field.clone()], base);
            columns.push(Insert {
                column: column.clone(),
                value,
            });
        }
        Ok(Query::Write(Write {
            table: table.name.clone(),
            action: Action::Insert(columns),
            filters: Vec::new(),
            by_key: None,
            returning: Some(table_select(table).row),
        }))
    }

    /// `update(q, f)` or `delete(q)`: the rows of a table that `q`
    /// chooses, changed by `f` or deleted (T182). Before them come only
    /// `filter`, `sortBy`, `take` and `skip` on a table; with a limit or
    /// an offset, the rows are those whose key ([`key_of`]) is in the
    /// select of `q` (T240, T241), and a sort alone chooses no rows, so it
    /// is left out.
    fn change(&mut self, node: &Node, function: &str, args: &[Node]) -> Out<Query> {
        // What the chain itself cannot be is reported first.
        let source = self.select(&args[0])?;
        if let Some(label) = not_chosen_by_filters(&args[0]) {
            return Err(self.report(
                Report::new(
                    node.id,
                    format!("`Query.{function}` writes the rows of a table that a query chooses"),
                    label,
                )
                .help(format!(
                    "start from the table and write only `Query.filter`, `Query.sortBy`, \
                     `Query.take` or `Query.skip` before it, as in \
                     `users->Query.filter(u => u.id == id)->Query.{function}`"
                )),
            ));
        }
        let table = table_of(&args[0]).expect("a chain of filters starts at a table");
        let rows = table_select(table).row;
        let plain = matches!(source.from, From::Table(_))
            && source.limit.is_none()
            && source.offset.is_none();
        let action = if function == "delete" {
            Action::Delete
        } else {
            Action::Update(self.sets(&args[1], table, &rows)?)
        };
        let whole = match &action {
            Action::Update(sets) => sets.iter().any(|(name, _)| is_in_a_key(table, name)),
            _ => true,
        };
        let (filters, by_key) = if plain {
            let many =
                matches!(action, Action::Update(_)) && !finds_one_row(table, &source.filters);
            let by_key = (key_of(table).filter(|_| many))
                .map(|key| chosen_by_key(table, &key, source.clone(), whole));
            (source.filters, by_key)
        } else {
            let Some(key) = key_of(table) else {
                return Err(self.report(
                    Report::new(
                        node.id,
                        format!(
                            "`Query.{function}` after `Query.take` or `Query.skip` needs a key"
                        ),
                        format!(
                            "the table `{}` has no `@primary` field, no required `@unique` \
                             field and no `@unique([...])`",
                            table.name
                        ),
                    )
                    .help(
                        "the rows are written by a key (`where <key> in (select <key> ... \
                         limit ...)`): mark the field that names a row `@primary`, a required \
                         field `@unique`, or several required fields `@unique([...])` on the \
                         type; or choose the rows with `Query.filter` alone",
                    ),
                ));
            };
            (vec![chosen_by_key(table, &key, source, whole)], None)
        };
        Ok(Query::Write(Write {
            table: table.name.clone(),
            action,
            filters,
            by_key,
            returning: Some(rows),
        }))
    }

    /// The columns the lambda of `update` changes, with their new values.
    fn sets(&mut self, node: &Node, table: &Table, row: &Row) -> Out<Vec<(String, Expr)>> {
        let lambda = self.lambda(node)?;
        let built = if lambda.body.kind == NodeKind::Outer {
            // A whole row from outside: each field a parameter.
            self.outer_row(&lambda.body, row)
        } else {
            self.with_row(lambda, row, |cx, body| cx.row(body))?
        };
        let Row::Record(fields) = built else {
            return Err(self.report(Report::new(
                lambda.body.id,
                "an update gives the whole row",
                "not a row of the table",
            )));
        };
        let mut sets = Vec::new();
        for (column, (_, value)) in table.columns.iter().zip(fields) {
            let Row::Leaf(expr, kind) = value else {
                return Err(self.unsupported(&lambda.body, "a record here"));
            };
            if expr == Expr::Column(column.name.clone()) {
                continue;
            }
            if column.generated == Some(Generated::Identity) {
                return Err(self.report(
                    Report::new(
                        lambda.body.id,
                        format!("`{}` is numbered by the database", column.field),
                        "changed here",
                    )
                    .help(format!(
                        "keep `{0}` as it is, as in `r => {{...row, {0}: r.{0}}}`: \
                         `@autoIncrement` gives each row its number once",
                        column.field
                    )),
                ));
            }
            // A string set to a UUID column is a UUID.
            let expr = match (expr, &column.kind) {
                (Expr::Param(i, Base::String), ColumnKind::Uuid) => Expr::Param(i, Base::Uuid),
                (expr @ (Expr::Literal(_) | Expr::Null), _) => expr,
                (expr, ColumnKind::Uuid) if kind.base == Base::String => {
                    Expr::ToUuid(Box::new(expr))
                }
                (expr, _) => expr,
            };
            sets.push((column.name.clone(), expr));
        }
        if sets.is_empty() {
            return Err(self.report(
                Report::new(
                    lambda.body.id,
                    "this update changes no column",
                    "the same row",
                )
                .help("give the row with the fields it changes, as in `u => {...u, name: \"Bo\"}`"),
            ));
        }
        Ok(sets)
    }

    /// `row`, with each leaf the parameter of its field of the value of
    /// `node`.
    fn outer_row(&mut self, node: &Node, row: &Row) -> Row {
        match row {
            Row::Record(fields) => Row::Record(
                fields
                    .iter()
                    .map(|(name, field)| {
                        let value = match field {
                            Row::Leaf(_, kind) => Row::Leaf(
                                self.param_at(node, vec![name.clone()], kind.base.clone()),
                                kind.clone(),
                            ),
                            other => other.clone(),
                        };
                        (name.clone(), value)
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    /// The condition of a filter.
    fn condition(&mut self, scope: &Scope) -> Out<Expr> {
        let node = scope.body;
        match self.value(scope, node)? {
            Row::Leaf(
                expr,
                Kind {
                    base: Base::Bool,
                    nullable: false,
                },
            ) => Ok(expr),
            _ => Err(self.report(Report::new(
                node.id,
                "a filter must be a `bool`",
                "not a `bool`",
            ))),
        }
    }

    /// The row the body of a `map` or the key of a `sortBy` builds.
    fn row(&mut self, scope: &Scope) -> Out<Row> {
        self.value(scope, scope.body)
    }

    /// `node` translated, in `scope`.
    fn value(&mut self, scope: &Scope, node: &Node) -> Out<Row> {
        match &node.kind {
            NodeKind::Param { depth, index } => {
                if *index != 0 || *depth >= scope.rows.len() {
                    return Err(self.report(Report::new(
                        node.id,
                        "this parameter is not a row",
                        "",
                    )));
                }
                Ok(scope.rows[scope.rows.len() - 1 - depth].clone())
            }
            // A field of a value from outside, as `...other` writes it.
            NodeKind::Field(value, name) if value.kind == NodeKind::Outer => {
                let kind = self.kind(node)?;
                let base = kind.base.clone();
                Ok(Row::Leaf(
                    self.param_at(value, vec![name.clone()], base),
                    kind,
                ))
            }
            NodeKind::Field(value, name) => match self.value(scope, value)? {
                Row::Optional { .. } => Err(self.report(maybe_missing(node.id))),
                Row::Record(fields) => match fields.into_iter().find(|(n, _)| n == name) {
                    Some((_, row)) => Ok(row),
                    None => {
                        Err(self.report(Report::new(node.id, format!("no field `{name}`"), "")))
                    }
                },
                _ => Err(self.report(Report::new(node.id, format!("no field `{name}`"), ""))),
            },
            NodeKind::Outer => {
                let kind = self.kind(node)?;
                Ok(Row::Leaf(self.param(node, kind.base.clone()), kind))
            }
            NodeKind::Built(_) => Err(self.report(
                Report::new(
                    node.id,
                    "a query cannot be a value in a lambda",
                    "a query here",
                )
                .help(
                    "look one row up with `Query.find` on a table in `Query.map`, \
                     or run the other query on its own",
                ),
            )),
            NodeKind::Literal(literal) => self.literal(node, literal),
            NodeKind::Constructor { name, args } if name == "Some" && args.len() == 1 => {
                match self.value(scope, &args[0])? {
                    Row::Leaf(_, kind) if kind.nullable => Err(self.report(
                        Report::new(
                            node.id,
                            "an `option` in an `option` cannot be translated to SQL",
                            "`Some(None)` and `None` would both be NULL",
                        )
                        .help("give the `option` itself, without the `Some`"),
                    )),
                    Row::Leaf(expr, kind) => Ok(Row::Leaf(
                        expr,
                        Kind {
                            nullable: true,
                            ..kind
                        },
                    )),
                    _ => Err(self.unsupported(node, "an option of a record")),
                }
            }
            NodeKind::Constructor { name, .. } => {
                Err(self.unsupported(node, &format!("the constructor `{name}` with a payload")))
            }
            NodeKind::Record(fields) => {
                let mut out = Vec::new();
                for (name, value) in fields {
                    out.push((name.clone(), self.value(scope, value)?));
                }
                Ok(Row::Record(out))
            }
            NodeKind::Tuple(items) => {
                let mut out = Vec::new();
                for item in items {
                    out.push(self.value(scope, item)?);
                }
                Ok(Row::Tuple(out))
            }
            NodeKind::Unary(op, value) => {
                let (expr, kind) = self.leaf(scope, value)?;
                match (op, &kind.base) {
                    (Unary::Not, Base::Bool) if !kind.nullable => {
                        Ok(Row::Leaf(Expr::Unary(UnaryOp::Not, Box::new(expr)), kind))
                    }
                    (Unary::Neg, Base::Int | Base::Float) if !kind.nullable => {
                        Ok(Row::Leaf(Expr::Unary(UnaryOp::Neg, Box::new(expr)), kind))
                    }
                    _ => Err(self.unsupported(node, "this operator")),
                }
            }
            NodeKind::Binary(op, a, b) => self.binary(scope, node, *op, a, b),
            NodeKind::Call {
                function,
                stdlib,
                args,
            } => self.call(scope, node, function, *stdlib, args),
            NodeKind::Read { function, args } if *function == "find" => {
                if self.joining.is_none() {
                    return Err(self.report(find_outside_map(node.id)));
                }
                self.find(scope, args)
            }
            NodeKind::Read { function, .. } => Err(self.report(
                Report::new(
                    node.id,
                    format!("`Query.{function}` cannot be used inside a lambda"),
                    "a query inside a query",
                )
                .help(
                    "look one row up with `Query.find` in `Query.map`, or run the other \
                     query on its own",
                ),
            )),
            NodeKind::Lambda(_) => Err(self.unsupported(node, "a function")),
            NodeKind::Derived { of, .. } => {
                Err(self.unsupported(node, &format!("the table of `{of}` as a value")))
            }
            NodeKind::Other(what) => Err(self.unsupported(node, what)),
        }
    }

    fn leaf(&mut self, scope: &Scope, node: &Node) -> Out<(Expr, Kind)> {
        match self.value(scope, node)? {
            Row::Leaf(expr, kind) => Ok((expr, kind)),
            Row::Optional { .. } => Err(self.report(maybe_missing(node.id))),
            _ => Err(self.unsupported(node, "a record here")),
        }
    }

    fn unsupported(&mut self, node: &Node, what: &str) -> Failed {
        self.report(
            Report::new(
                node.id,
                format!("{what} cannot be translated to SQL"),
                "the database cannot run this",
            )
            .help(AFTER_ALL),
        )
    }

    fn literal(&mut self, node: &Node, literal: &lambda::Literal) -> Out<Row> {
        let kind = self.kind(node)?;
        let expr = match literal {
            lambda::Literal::Int(n) => Expr::Literal(Literal::Int(*n)),
            lambda::Literal::Float(x) => Expr::Literal(Literal::Float(*x)),
            // A string with the characters that mark the holes of a query
            // put together when it runs (T181) is a parameter instead, and
            // so is one with the character that ends the text of a query.
            lambda::Literal::String(s)
                if s.contains([
                    '\0',
                    super::sql::INNER,
                    super::sql::PARAM_START,
                    super::sql::PARAM_END,
                ]) =>
            {
                self.param(node, Base::String)
            }
            lambda::Literal::String(s) => Expr::Literal(Literal::String(s.clone())),
            lambda::Literal::Bool(b) => Expr::Literal(Literal::Bool(*b)),
            lambda::Literal::Name(name) if name == "None" && kind.nullable => Expr::Null,
            lambda::Literal::Name(name) => Expr::Literal(Literal::String(name.clone())),
        };
        Ok(Row::Leaf(expr, kind))
    }

    /// The kind of a leaf of the type of `node`, or a report.
    fn kind(&mut self, node: &Node) -> Out<Kind> {
        match kind_of(&node.ty) {
            Some(kind) => Ok(kind),
            None => Err(self.report(
                Report::new(
                    node.id,
                    format!(
                        "a value of type `{}` cannot be a parameter",
                        node.ty.shown()
                    ),
                    "not a type a column holds",
                )
                .help(
                    "a parameter holds what a column holds: a number, a string, a `bool`, \
                     `bytes`, a variant without payloads, or an `option` of one",
                ),
            )),
        }
    }

    fn binary(&mut self, scope: &Scope, node: &Node, op: Binary, a: &Node, b: &Node) -> Out<Row> {
        match op {
            Binary::Eq | Binary::Ne => {
                let left = self.value(scope, a)?;
                if left.has_optional() {
                    return Err(self.report(maybe_missing(node.id)));
                }
                let right = self.value(scope, b)?;
                let expr = self.equal(node, &left, &right, op == Binary::Ne)?;
                Ok(Row::Leaf(expr, bool_kind()))
            }
            Binary::And | Binary::Or => {
                let (left, _) = self.leaf(scope, a)?;
                let (right, _) = self.leaf(scope, b)?;
                let op = if op == Binary::And {
                    BinaryOp::And
                } else {
                    BinaryOp::Or
                };
                Ok(Row::Leaf(
                    Expr::Binary(op, Box::new(left), Box::new(right)),
                    bool_kind(),
                ))
            }
            Binary::Lt | Binary::Le | Binary::Gt | Binary::Ge => {
                let (left, lk) = self.leaf(scope, a)?;
                let (right, rk) = self.leaf(scope, b)?;
                let (left, right) = same_type(&left, &lk, &right, &rk);
                let op = match op {
                    Binary::Lt => BinaryOp::Lt,
                    Binary::Le => BinaryOp::Le,
                    Binary::Gt => BinaryOp::Gt,
                    _ => BinaryOp::Ge,
                };
                Ok(Row::Leaf(compare(op, left, &lk, right, &rk), bool_kind()))
            }
            Binary::Add | Binary::Sub | Binary::Mul | Binary::Div | Binary::Rem => {
                let (left, lk) = self.leaf(scope, a)?;
                let (right, _) = self.leaf(scope, b)?;
                if lk.nullable || !matches!(lk.base, Base::Int | Base::Float) {
                    return Err(self.unsupported(node, "this operator"));
                }
                if op == Binary::Rem && lk.base == Base::Float {
                    return Err(self.report(
                        Report::new(
                            node.id,
                            "`%` of floats cannot be translated to SQL",
                            "SQL has no remainder of floats as Hex has",
                        )
                        .help(AFTER_ALL),
                    ));
                }
                let op = match op {
                    Binary::Add => BinaryOp::Add,
                    Binary::Sub => BinaryOp::Sub,
                    Binary::Mul => BinaryOp::Mul,
                    Binary::Div => BinaryOp::Div,
                    _ => BinaryOp::Rem,
                };
                Ok(Row::Leaf(
                    Expr::Binary(op, Box::new(left), Box::new(right)),
                    lk,
                ))
            }
            Binary::Other(written) => Err(self.unsupported(node, &format!("`{written}`"))),
        }
    }

    /// `left == right` (or `!=`), leaf by leaf for records and tuples.
    fn equal(&mut self, node: &Node, left: &Row, right: &Row, negated: bool) -> Out<Expr> {
        if left.has_optional() || right.has_optional() {
            return Err(self.report(maybe_missing(node.id)));
        }
        let (l, r) = (left.leaves(), right.leaves());
        if l.len() != r.len() {
            return Err(self.unsupported(node, "this comparison"));
        }
        let mut parts = l.iter().zip(&r).map(|((_, a, ak), (_, b, bk))| {
            let (a, b) = same_type(a, ak, b, bk);
            if matches!(a, Expr::Null) || matches!(b, Expr::Null) {
                let value = if matches!(a, Expr::Null) { b } else { a };
                Expr::IsNull {
                    negated,
                    value: Box::new(value),
                }
            } else if ak.nullable || bk.nullable {
                Expr::Same {
                    negated,
                    a: Box::new(a),
                    b: Box::new(b),
                }
            } else {
                let op = if negated { BinaryOp::Ne } else { BinaryOp::Eq };
                Expr::Binary(op, Box::new(a), Box::new(b))
            }
        });
        let first = parts.next().ok_or(Failed)?;
        let join = if negated { BinaryOp::Or } else { BinaryOp::And };
        Ok(parts.fold(first, |acc, p| {
            Expr::Binary(join, Box::new(acc), Box::new(p))
        }))
    }

    fn call(
        &mut self,
        scope: &Scope,
        node: &Node,
        function: &str,
        stdlib: bool,
        args: &[Node],
    ) -> Out<Row> {
        let takes = match function {
            "String.startsWith" | "String.endsWith" | "String.includes" => 2,
            "String.toLowerCase" | "Option.isNone" | "Option.isSome" => 1,
            _ => 0,
        };
        if stdlib && args.len() < takes {
            // An error of its type already.
            return Err(Failed);
        }
        let known = if stdlib {
            match function {
                "String.startsWith" => Some(Func::StartsWith),
                "String.endsWith" => Some(Func::EndsWith),
                "String.includes" => Some(Func::Includes),
                "String.toLowerCase" => Some(Func::Lower),
                "Option.isNone" | "Option.isSome" => {
                    let (value, _) = self.leaf(scope, &args[0])?;
                    return Ok(Row::Leaf(
                        Expr::IsNull {
                            negated: function == "Option.isSome",
                            value: Box::new(value),
                        },
                        bool_kind(),
                    ));
                }
                _ => None,
            }
        } else {
            None
        };
        let Some(func) = known else {
            return Err(self.report(
                Report::new(
                    node.id,
                    format!("`{function}` cannot run in the database"),
                    "a function SQL has no form for",
                )
                .help(AFTER_ALL),
            ));
        };
        let mut values = Vec::new();
        for arg in args {
            let (expr, kind) = self.leaf(scope, arg)?;
            if kind.nullable {
                return Err(self.unsupported(arg, "an `option` here"));
            }
            values.push(match kind.base {
                Base::Uuid => Expr::UuidText(Box::new(expr)),
                _ => expr,
            });
        }
        let kind = if func == Func::Lower {
            Kind {
                base: Base::String,
                nullable: false,
            }
        } else {
            bool_kind()
        };
        Ok(Row::Leaf(
            Expr::Func {
                func,
                args: values,
                at: node.id,
            },
            kind,
        ))
    }
}

/// `Query.find` outside the lambda of `Query.map`.
fn find_outside_map(at: NodeId) -> Report {
    Report::new(
        at,
        "`Query.find` looks a row up for each row of `Query.map`",
        "not in the lambda of `Query.map`",
    )
    .help(
        "give the row it finds a field in `Query.map`, as in `orders->Query.map(o => \
         {total: o.total, user: users->Query.find(u => u.id == o.userId)})`; to find one \
         row on its own, use `Query.filter` with `Query.first`",
    )
}

/// A row `Query.find` gave, used where its fields are needed.
fn maybe_missing(at: NodeId) -> Report {
    Report::new(
        at,
        "the row `Query.find` gives may be missing",
        "an `option` of a row",
    )
    .help(
        "give the whole row in `Query.map`, and read its fields after `Query.all`; to keep \
         only the rows that have one, filter on the column that references it",
    )
}

/// The lambda of `Query.find` that does not compare a key with a value.
fn not_by_key(at: NodeId, table: &Table, params: &[(String, crate::reflect::TypeShape)]) -> Report {
    let p = params.first().map_or("x", |(name, _)| name.as_str());
    let key = (table.columns.iter())
        .find(|c| c.primary)
        .or_else(|| table.columns.iter().find(|c| c.unique))
        .map_or("id", |c| c.field.as_str());
    Report::new(
        at,
        "`Query.find` looks a row up by its key",
        "not `==` between a key and a value",
    )
    .help(format!(
        "compare a key of `{}` with a value of the row of `Query.map`: \
         `{p} => {p}.{key} == ...`",
        table.name
    ))
}

/// Whether `expr` reads a column of the join `alias`.
fn mentions(expr: &Expr, alias: &str) -> bool {
    reads(
        expr,
        &|e| matches!(e, Expr::Joined { alias: a, .. } if a == alias),
    )
}

/// Whether `is` is true of a column that `expr` reads.
fn reads(expr: &Expr, is: &dyn Fn(&Expr) -> bool) -> bool {
    match expr {
        Expr::Joined { .. } | Expr::Column(_) => is(expr),
        Expr::Param(..) | Expr::Literal(_) | Expr::Null | Expr::CountAll => false,
        Expr::Unary(_, e)
        | Expr::IsNull { value: e, .. }
        | Expr::AtLeastZero(e)
        | Expr::UuidText(e)
        | Expr::AsUuid(e)
        | Expr::ToUuid(e)
        | Expr::Rank { value: e, .. } => reads(e, is),
        Expr::Binary(_, a, b) | Expr::Same { a, b, .. } => reads(a, is) || reads(b, is),
        Expr::Func { args, .. } => args.iter().any(|a| reads(a, is)),
        // A select of its own: its columns are not those of `expr`.
        Expr::In { values, .. } => values.iter().any(|v| reads(v, is)),
    }
}

/// The lambda whose body is translated, with the rows its parameters,
/// and those of the lambdas around it, stand for.
struct Scope<'n> {
    rows: Vec<Row>,
    body: &'n Node,
}

/// `a` and `b`, which are compared, as one type where they differ only as a
/// string and a UUID.
fn same_type(a: &Expr, ak: &Kind, b: &Expr, bk: &Kind) -> (Expr, Expr) {
    match (&ak.base, &bk.base) {
        (Base::Uuid, Base::String) => uuid_and_text(a, b),
        (Base::String, Base::Uuid) => {
            let (b, a) = uuid_and_text(b, a);
            (a, b)
        }
        _ => (a.clone(), b.clone()),
    }
}

/// A UUID is a `string` to the program, equal to the text it is written as
/// and to no other: as a UUID, `text` would be an error when it is none,
/// and its capitals would not count. A parameter says at run time which it
/// is, and `super::sql` writes the comparison for both.
fn uuid_and_text(uuid: &Expr, text: &Expr) -> (Expr, Expr) {
    match text {
        Expr::Param(i, Base::String) => (uuid.clone(), Expr::Param(*i, Base::Uuid)),
        Expr::Null => (uuid.clone(), Expr::Null),
        Expr::Literal(Literal::String(s)) if is_uuid(s) => (uuid.clone(), text.clone()),
        _ => (Expr::UuidText(Box::new(uuid.clone())), text.clone()),
    }
}

/// Whether `text` is a UUID as a database writes it.
fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && (text.bytes().enumerate()).all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == b'-',
            _ => matches!(c, b'0'..=b'9' | b'a'..=b'f'),
        })
}

fn bool_kind() -> Kind {
    Kind {
        base: Base::Bool,
        nullable: false,
    }
}

/// Why the rows of the chain `node` are not chosen from a table by
/// `filter`, `sortBy`, `take` and `skip` alone, which `update` and
/// `delete` need (T182, T240): the label of the error, or `None`.
fn not_chosen_by_filters(node: &Node) -> Option<&'static str> {
    match &node.kind {
        NodeKind::Derived { table: Some(_), .. } => None,
        NodeKind::Read { function, args } => match *function {
            "filter" | "sortBy" | "take" | "skip" => args
                .first()
                .map_or(Some("not rows of a table"), not_chosen_by_filters),
            "map" => Some("the query before it is mapped"),
            _ => Some("not rows of a table"),
        },
        NodeKind::Built(_) => Some("the query before it is a value"),
        _ => Some("not rows of a table"),
    }
}

/// The columns that find the rows an `update` or a `delete` after `take`
/// or `skip` writes (D184 (b), T241): the primary key; or else the first
/// required `@unique` column, in the order of the fields; or else the
/// first `@unique([...])` of the type, whose columns are all required.
/// `None` for a table without any.
fn key_of(table: &Table) -> Option<Vec<&Column>> {
    if let Some(key) = table.columns.iter().find(|c| c.primary) {
        return Some(vec![key]);
    }
    if let Some(key) = table.columns.iter().find(|c| c.unique && !c.nullable) {
        return Some(vec![key]);
    }
    let key = table.unique_keys.first()?;
    (key.columns.iter())
        .map(|name| table.columns.iter().find(|c| &c.name == name))
        .collect()
}

/// The rows of `table` that `source` chooses, by their `key`. `whole` as in
/// [`Expr::In`].
fn chosen_by_key(table: &Table, key: &[&Column], source: Select, whole: bool) -> Expr {
    // The key, as `source` names it: its columns, or their paths when the
    // select is inside another.
    let leaves = source.row.leaves();
    let row: Vec<Row> = (key.iter())
        .map(|column| {
            // A leaf for each column, in their order.
            (table.columns.iter().zip(&leaves))
                .find(|(c, _)| c.name == column.name)
                .map(|(_, (_, expr, kind))| Row::Leaf((*expr).clone(), (*kind).clone()))
                .expect("the row of a table has its key")
        })
        .collect();
    let row = match <[Row; 1]>::try_from(row) {
        Ok([one]) => one,
        Err(several) => Row::Tuple(several),
    };
    let limited = source.limit.is_some();
    let plain = matches!(source.from, From::Table(_)) && source.order.is_empty();
    let indexed = limited && plain && names_an_index(table, &source.filters);
    let select = Select {
        row,
        hidden: Vec::new(),
        ..source
    };
    Expr::In {
        values: key.iter().map(|c| Expr::Column(c.name.clone())).collect(),
        select: Box::new(select),
        whole,
        indexed,
    }
}

/// Whether `filters`, all of which hold, leave one row of `table` at most: a
/// key of it equals a value that is the same for every row.
fn finds_one_row(table: &Table, filters: &[Expr]) -> bool {
    fn equal<'e>(expr: &'e Expr, found: &mut Vec<&'e str>) {
        match expr {
            Expr::Binary(BinaryOp::And, a, b) => {
                equal(a, found);
                equal(b, found);
            }
            Expr::Binary(BinaryOp::Eq, a, b) => match (&**a, &**b) {
                (Expr::Column(name), value) | (value, Expr::Column(name))
                    if matches!(value, Expr::Param(..)) || value.is_literal() =>
                {
                    found.push(name);
                }
                _ => {}
            },
            _ => {}
        }
    }
    let mut found = Vec::new();
    filters.iter().for_each(|f| equal(f, &mut found));
    let has = |name: &String| found.contains(&name.as_str());
    (table.columns.iter()).any(|c| (c.primary || c.unique) && has(&c.name))
        || table.unique_keys.iter().any(|k| k.columns.iter().all(has))
}

/// Whether `filters` name a column that an index of `table` begins with, other
/// than that of the key its writes sort by ([`key_of`]).
fn names_an_index(table: &Table, filters: &[Expr]) -> bool {
    let sorted = key_of(table).and_then(|key| Some(key.first()?.name.clone()));
    let first = (table.indexes.iter().chain(&table.unique_keys))
        .filter_map(|index| index.columns.first())
        .chain((table.columns.iter()).filter(|c| c.unique).map(|c| &c.name));
    (first.filter(|name| Some(*name) != sorted.as_ref())).any(|name| {
        let named = |e: &Expr| matches!(e, Expr::Column(c) if c == name);
        filters.iter().any(|f| reads(f, &named))
    })
}

/// Whether the column `name` of `table` is one, or one of those, that finds
/// a row, so that another table may refer to it.
fn is_in_a_key(table: &Table, name: &str) -> bool {
    let alone = |c: &Column| c.name == name && (c.primary || c.unique);
    table.columns.iter().any(alone)
        || (table.unique_keys.iter()).any(|key| key.columns.iter().any(|c| c == name))
}

/// The table a chain of calls starts from.
fn table_of(node: &Node) -> Option<&Table> {
    match &node.kind {
        NodeKind::Derived {
            table: Some(table), ..
        } => Some(table),
        NodeKind::Read { args, .. } => table_of(args.first()?),
        _ => None,
    }
}

fn base_of(kind: &ColumnKind) -> Base {
    match kind {
        ColumnKind::Int => Base::Int,
        ColumnKind::Float => Base::Float,
        ColumnKind::String => Base::String,
        ColumnKind::Uuid => Base::Uuid,
        ColumnKind::Bool => Base::Bool,
        ColumnKind::Bytes => Base::Bytes,
        ColumnKind::Date => Base::Date,
        ColumnKind::Enum(ctors) => Base::Enum(ctors.clone()),
    }
}

/// The select of all the rows of `table`.
pub fn table_select(table: &Table) -> Select {
    let fields = table
        .columns
        .iter()
        .map(|c| {
            let kind = Kind {
                base: base_of(&c.kind),
                nullable: c.nullable,
            };
            (
                c.field.clone(),
                Row::Leaf(Expr::Column(c.name.clone()), kind),
            )
        })
        .collect();
    Select {
        from: From::Table(table.name.clone()),
        joins: Vec::new(),
        row: Row::Record(fields),
        hidden: Vec::new(),
        filters: Vec::new(),
        order: Vec::new(),
        limit: None,
        offset: None,
    }
}

/// `select` for a query that reads no column of its rows.
fn rowless(select: Select) -> Select {
    Select {
        row: Row::Tuple(Vec::new()),
        ..select
    }
}

/// The kind of a leaf of a type, or `None` for a type a column does not
/// hold.
fn kind_of(ty: &TypeShape) -> Option<Kind> {
    let (inner, nullable) = match ty {
        TypeShape::Option(inner) => (inner.as_ref(), true),
        other => (other, false),
    };
    let base = match inner {
        TypeShape::Int {
            bits: 64,
            signed: true,
        } => Base::Int,
        TypeShape::Float { bits: 64 } => Base::Float,
        TypeShape::String => Base::String,
        TypeShape::Bool => Base::Bool,
        TypeShape::Bytes => Base::Bytes,
        TypeShape::Date => Base::Date,
        TypeShape::Enum { constructors, .. } => Base::Enum(constructors.clone()),
        _ => return None,
    };
    Some(Kind { base, nullable })
}

/// The key of a sort on `expr`, in Hex's order.
fn order_by(expr: Expr, kind: &Kind, desc: bool) -> Order {
    let expr = match &kind.base {
        Base::Enum(constructors) => rank(expr, constructors),
        _ => expr,
    };
    Order {
        expr,
        desc,
        nullable: kind.nullable,
        bytes: kind.base == Base::String,
        truth: kind.base == Base::Bool,
    }
}

/// The index of the constructor `expr` names: a number for a literal.
fn rank(expr: Expr, constructors: &[String]) -> Expr {
    match &expr {
        Expr::Literal(Literal::String(name)) => {
            let index = constructors.iter().position(|c| c == name).unwrap_or(0);
            Expr::Literal(Literal::Int(index as i128))
        }
        Expr::Null => Expr::Null,
        _ => Expr::Rank {
            value: Box::new(expr),
            constructors: constructors.to_vec(),
        },
    }
}

/// `left op right` in Hex's order: a variant by its constructors' order,
/// and `None` before any `Some`.
fn compare(op: BinaryOp, left: Expr, lk: &Kind, right: Expr, rk: &Kind) -> Expr {
    let (left, right) = match (&lk.base, &rk.base) {
        (Base::Enum(constructors), _) | (_, Base::Enum(constructors)) => {
            (rank(left, constructors), rank(right, constructors))
        }
        _ => (left, right),
    };
    let plain = Expr::Binary(op, Box::new(left.clone()), Box::new(right.clone()));
    if !lk.nullable && !rk.nullable {
        return plain;
    }
    // `None` is below every `Some`, and the result is never NULL, so that
    // `!` of it is what Hex gives: each part is `false` or `true`.
    let is = |e: &Expr, nullable: bool, negated: bool| {
        nullable.then(|| Expr::IsNull {
            negated,
            value: Box::new(e.clone()),
        })
    };
    // `x is null` is `None` when `x` cannot be NULL (false); `x is not
    // null` is `None` then too (true, so left out of an `and`).
    let (a_null, a_some) = (is(&left, lk.nullable, false), is(&left, lk.nullable, true));
    let (b_null, b_some) = (
        is(&right, rk.nullable, false),
        is(&right, rk.nullable, true),
    );
    let both = all(vec![a_some.clone(), b_some.clone(), Some(plain.clone())]);
    let (none_part, value_part) = match op {
        // `None < Some`, and two values compared when both are there.
        BinaryOp::Lt => (a_null.map(|n| all(vec![Some(n), b_some])), both),
        BinaryOp::Le => (a_null, all(vec![b_some, Some(plain)])),
        BinaryOp::Gt => (b_null.map(|n| all(vec![Some(n), a_some])), both),
        _ => (b_null, all(vec![a_some, Some(plain)])),
    };
    match none_part {
        Some(none) => Expr::Binary(BinaryOp::Or, Box::new(none), Box::new(value_part)),
        None => value_part,
    }
}

/// `parts` that are there, joined by `and` (at least one is).
fn all(parts: Vec<Option<Expr>>) -> Expr {
    parts
        .into_iter()
        .flatten()
        .reduce(|a, b| Expr::Binary(BinaryOp::And, Box::new(a), Box::new(b)))
        .expect("a part")
}
