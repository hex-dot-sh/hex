//! The SQL of a [`Query`] in one dialect (D140 point 5, T180), written when
//! the program is built, for each dialect it runs queries on. What
//! differs between databases is asked of the [`Dialect`]; the rest is
//! written once here.

use super::dialect::{default_of, Dialect};
use super::tree::*;
use crate::reflect::lambda::NodeId;

/// A part of a query the dialect has no form for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    pub at: NodeId,
    /// What it is, as the program writes it: `String.includes`.
    pub what: String,
    pub dialect: &'static str,
}

impl Unsupported {
    /// The error for the program, at the expression of `at`, `span`.
    pub fn diagnostic(&self, span: hex_syntax::Span) -> hex_syntax::Diagnostic {
        hex_syntax::Diagnostic::error(
            format!(
                "`{}` cannot be translated to SQL for {}",
                self.what, self.dialect
            ),
            span,
        )
        .with_label(format!(
            "{} has no form for it, and this program runs queries on {}",
            self.dialect, self.dialect
        ))
        .with_help("call it on the rows `Query.all` returns, after the query has run")
    }
}

type Out = Result<String, Unsupported>;

/// Where the text of the query of a value goes, in a query built on it
/// (T181, [`From::Value`]).
pub const INNER: char = '\u{1}';
/// Around the number of a parameter, from 1, in the text of a query put
/// inside another when it runs ([`write_inner`]): the number is counted
/// again after the parameters of the queries around it.
pub const PARAM_START: char = '\u{2}';
pub const PARAM_END: char = '\u{3}';

/// The SQL of `query` in `dialect`.
pub fn write(dialect: &dyn Dialect, query: &Query) -> Out {
    let w = Writer::new(dialect, false);
    match query {
        Query::Rows(select) => w.select(select, false),
        Query::Count(select) => w.count(select),
        Query::Exists(select) => {
            let inner = w.body("1", select, true, false)?;
            Ok(dialect.exists(&inner))
        }
        Query::Write(write) => w.write(write),
    }
}

/// The SQL of `query` in `dialect` as a select inside a query built on it
/// (T181): its columns named by the paths of its row's leaves, then
/// [`RANK`], with each parameter's number between [`PARAM_START`] and
/// [`PARAM_END`]. A query that writes rows cannot be inside another, and
/// has no such text: it is empty.
pub fn write_inner(dialect: &dyn Dialect, query: &Query) -> Out {
    let w = Writer::new(dialect, true);
    let rank = |value: String| {
        format!(
            "select ({value}) as {}, 0 as {}",
            dialect.quote("value"),
            dialect.quote(RANK)
        )
    };
    match query {
        Query::Rows(select) => w.inner(select),
        Query::Count(select) => Ok(rank(w.count(select)?)),
        Query::Exists(select) => {
            let inner = w.body("1", select, true, false)?;
            Ok(rank(dialect.exists(&inner)))
        }
        Query::Write(_) => Ok(String::new()),
    }
}

/// Whether the text of `query` is put together when it runs: it is built
/// on the query of a value (T181).
pub fn is_built_on_value(query: &Query) -> bool {
    fn select(s: &Select) -> bool {
        match &s.from {
            From::Value(_) => true,
            From::Select(inner, _) => select(inner),
            From::Table(_) => false,
        }
    }
    match query {
        Query::Rows(s) | Query::Count(s) | Query::Exists(s) => select(s),
        Query::Write(_) => false,
    }
}

struct Writer<'d> {
    d: &'d dyn Dialect,
    /// Whether parameters are written as holes ([`write_inner`]).
    holes: bool,
    /// The name a column of the select being written is written with:
    /// its `from`'s, when it has joins (T181).
    source: std::cell::RefCell<Option<String>>,
}

impl<'d> Writer<'d> {
    fn new(d: &'d dyn Dialect, holes: bool) -> Writer<'d> {
        Writer {
            d,
            holes,
            source: std::cell::RefCell::new(None),
        }
    }

    /// `f`, with the columns of `select`'s `from` written with its name
    /// when it has joins.
    fn scoped<T>(&self, select: &Select, f: impl FnOnce() -> T) -> T {
        let name = (!select.joins.is_empty()).then(|| select.from.name().to_string());
        let before = self.source.replace(name);
        let out = f();
        self.source.replace(before);
        out
    }

    /// `select`, with its columns named by their path when `aliased`: a
    /// select inside another.
    fn select(&self, select: &Select, aliased: bool) -> Out {
        let columns = self.columns(select, aliased)?;
        self.select_with(select, columns, aliased)
    }

    fn columns(&self, select: &Select, aliased: bool) -> Result<Vec<String>, Unsupported> {
        self.scoped(select, || {
            let mut columns = Vec::new();
            for (path, expr, kind) in select.row.leaves() {
                let written = self.alone(expr, kind, aliased)?;
                let column = self.column(expr, written, &path, aliased);
                // The program reads what the outermost select gives.
                columns.push(if aliased {
                    column
                } else {
                    self.read(column, kind)
                });
            }
            for (expr, alias) in &select.hidden {
                columns.push(self.column(expr, self.expr(expr)?, alias, true));
            }
            Ok(columns)
        })
    }

    /// `select` inside a query built on it ([`write_inner`]): aliased,
    /// with [`RANK`] numbering its rows in its order.
    fn inner(&self, select: &Select) -> Out {
        // A UUID is a `string` to the program, so text to the query
        // around it.
        let leaves = select.row.leaves();
        let mut kinds = leaves.iter().map(|(_, _, kind)| &kind.base);
        let texts = Select {
            row: select.row.map_leaves(&mut |_, e| match kinds.next() {
                Some(Base::Uuid) => Expr::UuidText(Box::new(e.clone())),
                _ => e.clone(),
            }),
            ..select.clone()
        };
        let select = &texts;
        let mut columns = self.columns(select, true)?;
        let rank = if select.order.is_empty() {
            "0".to_string()
        } else {
            let keys = self.scoped(select, || self.order_keys(select, false))?;
            format!("row_number() over (order by {keys})")
        };
        columns.push(format!("{rank} as {}", self.d.quote(RANK)));
        self.select_with(select, columns, true)
    }

    /// `select`, whose row is one leaf, giving that leaf alone, unnamed:
    /// the keys of `in (select ...)` (T240).
    fn select_key(&self, select: &Select) -> Out {
        let mut columns = Vec::new();
        self.scoped(select, || {
            for (_, expr, _) in select.row.leaves() {
                columns.push(self.expr(expr)?);
            }
            Ok(())
        })?;
        self.select_with(select, columns, false)
    }

    /// `count(*)` of the rows of `select`.
    fn count(&self, select: &Select) -> Out {
        if select.limit.is_some() || select.offset.is_some() {
            let inner = self.body("1", select, true, false)?;
            Ok(format!(
                "select count(*) from ({inner}) as {}",
                self.d.quote("q")
            ))
        } else {
            self.body("count(*)", select, false, false)
        }
    }

    fn column(&self, expr: &Expr, written: String, name: &str, aliased: bool) -> String {
        match expr {
            Expr::Column(c) if !aliased || c == name => written,
            _ if aliased && written == self.d.quote(name) => written,
            _ if aliased => format!("{written} as {}", self.d.quote(name)),
            _ => written,
        }
    }

    /// A value of a row, which has nothing beside it that says its type.
    /// Inside another select (`inner`), it is also what the queries around
    /// it compare: a string by its bytes, as a column of a table.
    fn alone(&self, expr: &Expr, kind: &Kind, inner: bool) -> Out {
        let mut written = self.expr(expr)?;
        let untyped = matches!(expr, Expr::Null | Expr::Literal(Literal::String(_)));
        // The function that reads a date needs its type too.
        let typed = inner || kind.base == Base::Date;
        if number(expr).is_some() || (typed && untyped) {
            written = self.d.typed(&written, &kind.base);
        }
        let text = kind.base == Base::String || matches!(expr, Expr::UuidText(_));
        if inner && text && !matches!(expr, Expr::Column(_) | Expr::Joined { .. }) {
            written = self.d.bytes_order(&written);
        }
        Ok(written)
    }

    /// `select` giving `columns`, those of its row, with their names when
    /// `aliased`.
    fn select_with(&self, select: &Select, columns: Vec<String>, aliased: bool) -> Out {
        let hides = names_other_columns(select, aliased);
        self.body(&columns.join(", "), select, true, hides)
    }

    /// `select <columns> from ...`, sorted, limited and offset when
    /// `rows`. A name alone in `order by` is a name `columns` gives when
    /// there is one, before a column of `from`: when it may be the name of
    /// something else (`hides`), the sort keys say that they are `from`'s.
    fn body(&self, columns: &str, select: &Select, rows: bool, hides: bool) -> Out {
        let from = match &select.from {
            From::Table(name) => self.d.quote(name),
            From::Select(inner, name) => {
                format!("({}) as {}", self.select(inner, true)?, self.d.quote(name))
            }
            From::Value(name) => format!("({INNER}) as {}", self.d.quote(name)),
        };
        let mut sql = format!("select {columns} from {from}");
        let rest = self.scoped(select, || {
            let mut sql = String::new();
            for join in &select.joins {
                sql.push_str(&format!(
                    " {} join {} as {} on {}",
                    if join.inner { "inner" } else { "left" },
                    self.d.quote(&join.table),
                    self.d.quote(&join.alias),
                    self.condition(&join.on)?
                ));
            }
            sql.push_str(&self.filters(&select.filters)?);
            if !rows {
                return Ok(sql);
            }
            if !select.order.is_empty() {
                sql.push_str(" order by ");
                sql.push_str(&self.order_keys(select, hides)?);
            }
            let limit = select.limit.as_ref().map(|e| self.expr(e)).transpose()?;
            let offset = select.offset.as_ref().map(|e| self.expr(e)).transpose()?;
            let tail = self.d.limit_offset(limit.as_deref(), offset.as_deref());
            if !tail.is_empty() {
                sql.push(' ');
                sql.push_str(&tail);
            }
            Ok(sql)
        })?;
        sql.push_str(&rest);
        Ok(sql)
    }

    /// The keys of `order by`, in Hex's order; `whole` writes a column with
    /// the name of the `from` it is of.
    fn order_keys(&self, select: &Select, whole: bool) -> Out {
        let mut keys = Vec::new();
        for o in &select.order {
            let mut key = match &o.expr {
                Expr::Column(name) if whole => {
                    let from = self.d.quote(select.from.name());
                    format!("{from}.{}", self.d.quote(name))
                }
                Expr::Column(_) | Expr::Joined { .. } => self.expr(&o.expr)?,
                expr if o.truth => self.d.truth_order(&self.operand(expr)?),
                expr => self.expr(expr)?,
            };
            if o.bytes {
                key = self.d.bytes_order(&key);
            }
            if o.desc {
                key.push_str(" desc");
            }
            // `None` sorts before any value, as in Hex.
            if o.nullable {
                key.push_str(if o.desc {
                    " nulls last"
                } else {
                    " nulls first"
                });
            }
            keys.push(key);
        }
        Ok(keys.join(", "))
    }

    /// ` where` and `filters`, all of which must hold, or nothing.
    fn filters(&self, filters: &[Expr]) -> Out {
        if filters.is_empty() {
            return Ok(String::new());
        }
        let mut parts = Vec::new();
        for f in filters {
            parts.push(if filters.len() > 1 {
                self.condition_operand(f)?
            } else {
                self.condition(f)?
            });
        }
        Ok(format!(" where {}", parts.join(" and ")))
    }

    /// `expr` as the condition that chooses rows, where NULL chooses as few
    /// as false does.
    fn condition(&self, expr: &Expr) -> Out {
        match expr {
            Expr::Binary(op @ (BinaryOp::And | BinaryOp::Or), a, b) => Ok(format!(
                "{} {} {}",
                self.condition_operand(a)?,
                written(*op),
                self.condition_operand(b)?
            )),
            _ => match (self.with_uuid(expr, true)?, expr) {
                (Some(written), _) => Ok(written),
                (None, Expr::Same { negated, a, b }) if !negated => {
                    let (left, right) = (self.operand(a)?, self.operand(b)?);
                    let is_param = |e: &Expr| matches!(e, Expr::Param(..));
                    Ok(if a.is_literal() || b.is_literal() {
                        format!("{left} = {right}")
                    } else if is_param(a) || is_param(b) {
                        self.d.finds(&left, &right)
                    } else {
                        self.d.same(&left, &right, false)
                    })
                }
                _ => self.expr(expr),
            },
        }
    }

    fn condition_operand(&self, expr: &Expr) -> Out {
        match expr {
            Expr::Binary(..) | Expr::Same { .. } => Ok(format!("({})", self.condition(expr)?)),
            _ => self.operand(expr),
        }
    }

    /// A column the program reads, as the dialect gives a value of `kind`.
    fn read(&self, column: String, kind: &Kind) -> String {
        match kind.base {
            Base::Date => self.d.read_date(&column),
            _ => column,
        }
    }

    /// `insert`, `update` or `delete`, with `returning` the rows written.
    fn write(&self, write: &Write) -> Out {
        let table = self.d.quote(&write.table);
        let mut sql = match &write.action {
            Action::Insert(columns) => {
                let mut names = Vec::new();
                let mut values = Vec::new();
                for insert in columns {
                    if insert.value == Expr::Null {
                        continue;
                    }
                    let value = self.expr(&insert.value)?;
                    names.push(self.d.quote(&insert.column.name));
                    // `None` in a field the database fills in is its default.
                    values.push(match (&insert.value, default_of(self.d, &insert.column)) {
                        (Expr::Param(..), Some(default)) => format!("coalesce({value}, {default})"),
                        _ => value,
                    });
                }
                if names.is_empty() {
                    format!("insert into {table} default values")
                } else {
                    format!(
                        "insert into {table} ({}) values ({})",
                        names.join(", "),
                        values.join(", ")
                    )
                }
            }
            Action::Update(sets) => {
                let mut parts = Vec::new();
                for (column, value) in sets {
                    parts.push(format!("{} = {}", self.d.quote(column), self.expr(value)?));
                }
                format!("update {table} set {}", parts.join(", "))
            }
            Action::Delete => format!("delete from {table}"),
        };
        sql.push_str(&self.filters(&write.filters)?);
        if let Some(row) = &write.returning {
            let mut columns = Vec::new();
            for (_, expr, kind) in row.leaves() {
                columns.push(self.read(self.expr(expr)?, kind));
            }
            sql.push(' ');
            sql.push_str(&self.d.returning(&columns));
        }
        Ok(sql)
    }

    /// `expr`, in parentheses unless it stands alone.
    fn operand(&self, expr: &Expr) -> Out {
        let written = self.expr(expr)?;
        Ok(match expr {
            Expr::Column(_)
            | Expr::Joined { .. }
            | Expr::Param(..)
            | Expr::Null
            | Expr::Rank { .. }
            | Expr::CountAll
            | Expr::AtLeastZero(_)
            | Expr::UuidText(_)
            | Expr::AsUuid(_)
            | Expr::ToUuid(_)
            | Expr::Func {
                func: Func::Lower, ..
            } => written,
            Expr::Literal(Literal::Int(n)) if *n >= 0 => written,
            // Not `-0.0`, which has its sign and is no less than 0.0.
            Expr::Literal(Literal::Float(x)) if !x.is_sign_negative() => written,
            Expr::Literal(Literal::String(_) | Literal::Bool(_)) => written,
            _ => format!("({written})"),
        })
    }

    /// The comparison `expr` of a UUID with a parameter of the program, any
    /// string, where the database has a type for UUIDs. As a UUID the
    /// parameter is NULL when it is none, which finds a row by its index;
    /// the rest of the condition is what the comparison is then, unless
    /// NULL is as good as false there (`choosing`).
    fn with_uuid(&self, expr: &Expr, choosing: bool) -> Result<Option<String>, Unsupported> {
        let (Expr::Binary(_, a, b) | Expr::Same { a, b, .. }) = expr else {
            return Ok(None);
        };
        let (n, uuid, first) = match (&**a, &**b) {
            (Expr::Param(n, Base::Uuid), uuid) => (n, uuid, false),
            (uuid, Expr::Param(n, Base::Uuid)) => (n, uuid, true),
            _ => return Ok(None),
        };
        let text = self.expr(&Expr::Param(*n, Base::String))?;
        let Some(is) = self.d.is_uuid(&text) else {
            return Ok(None);
        };
        let uuid = self.operand(uuid)?;
        let of_text = self.d.as_uuid(&text);
        let pair = |uuid: &str, op: &str, text: &str| match first {
            true => format!("{uuid} {op} {text}"),
            false => format!("{text} {op} {uuid}"),
        };
        Ok(Some(match expr {
            Expr::Binary(BinaryOp::Eq, ..) if choosing => pair(&uuid, "=", &of_text),
            Expr::Binary(BinaryOp::Eq, ..) => {
                format!("{} and {is}", pair(&uuid, "=", &of_text))
            }
            Expr::Binary(BinaryOp::Ne, ..) => {
                format!("{} or not ({is})", pair(&uuid, "<>", &of_text))
            }
            Expr::Binary(op, ..) => {
                let as_text = self.d.bytes_order(&self.d.uuid_text(&uuid));
                format!(
                    "({is} and {}) or (not ({is}) and {})",
                    pair(&uuid, written(*op), &of_text),
                    pair(&as_text, written(*op), &text)
                )
            }
            Expr::Same { negated: false, .. } if choosing => format!(
                "{} or ({uuid} is null and {text} is null)",
                pair(&uuid, "=", &of_text)
            ),
            Expr::Same { negated: false, .. } => format!(
                "{} and ({text} is null or {is})",
                self.d.same(&uuid, &of_text, false)
            ),
            _ => format!(
                "{} or ({text} is not null and not ({is}))",
                self.d.same(&uuid, &of_text, true)
            ),
        }))
    }

    fn expr(&self, expr: &Expr) -> Out {
        if let Some(written) = self.with_uuid(expr, false)? {
            return Ok(written);
        }
        Ok(match expr {
            Expr::Column(name) => match &*self.source.borrow() {
                Some(source) => format!("{}.{}", self.d.quote(source), self.d.quote(name)),
                None => self.d.quote(name),
            },
            Expr::Joined { alias, column } => {
                format!("{}.{}", self.d.quote(alias), self.d.quote(column))
            }
            Expr::Param(i, base) => {
                let n = if self.holes {
                    format!("{PARAM_START}{}{PARAM_END}", i + 1)
                } else {
                    (i + 1).to_string()
                };
                self.d.param(&n, base)
            }
            Expr::Literal(literal) => self.d.literal(&literal_of(literal)),
            Expr::Null => "null".to_string(),
            Expr::Unary(UnaryOp::Not, value) => format!("not {}", self.operand(value)?),
            Expr::Unary(UnaryOp::Neg, value) => format!("-{}", self.operand(value)?),
            Expr::Binary(op, a, b) => {
                let op = written(*op);
                let mut left = self.operand(a)?;
                if let (Some(base), Some(_)) = (number(a), number(b)) {
                    left = self.d.typed(&self.expr(a)?, &base);
                } else if free_text(a) && free_text(b) {
                    left = self.d.bytes_order(&left);
                }
                format!("{left} {op} {}", self.operand(b)?)
            }
            Expr::Same { negated, a, b } => {
                self.d.same(&self.operand(a)?, &self.operand(b)?, *negated)
            }
            Expr::IsNull { negated, value } => {
                let value = match &**value {
                    // Any string of the program: one that is no UUID is not
                    // NULL either ([`Writer::with_uuid`]).
                    Expr::Param(n, Base::Uuid) => &Expr::Param(*n, Base::String),
                    value => value,
                };
                format!(
                    "{} is {}null",
                    self.operand(value)?,
                    if *negated { "not " } else { "" }
                )
            }
            Expr::Func { func, args, at } => {
                let mut written = Vec::new();
                let mut literals = Vec::new();
                for arg in args {
                    let mut one = self.operand(arg)?;
                    if *func == Func::Lower && free_text(arg) {
                        one = self.d.bytes_order(&one);
                    }
                    written.push(one);
                    literals.push(match arg {
                        Expr::Literal(Literal::String(s)) => Some(s.as_str()),
                        _ => None,
                    });
                }
                self.d
                    .func(*func, &written, &literals)
                    .ok_or_else(|| Unsupported {
                        at: *at,
                        what: func.hex_name().to_string(),
                        dialect: self.d.name(),
                    })?
            }
            Expr::Rank {
                value,
                constructors,
            } => {
                let mut sql = format!("case {}", self.operand(value)?);
                for (i, c) in constructors.iter().enumerate() {
                    let name = self.d.literal(&super::Literal::Constructor(c.clone()));
                    sql.push_str(&format!(" when {name} then {i}"));
                }
                sql.push_str(" end");
                sql
            }
            Expr::CountAll => "count(*)".to_string(),
            Expr::AtLeastZero(value) => self.d.at_least_zero(&self.expr(value)?),
            Expr::UuidText(value) => self.d.uuid_text(&self.operand(value)?),
            Expr::AsUuid(value) => self.d.as_uuid(&self.operand(value)?),
            Expr::ToUuid(value) => self.d.to_uuid(&self.operand(value)?),
            Expr::In {
                values,
                select,
                whole,
            } => {
                let written = (values.iter())
                    .map(|v| self.operand(v))
                    .collect::<Result<Vec<_>, _>>()?;
                // Several columns are a row value: `("a", "b") in (...)`.
                let value = match written.as_slice() {
                    [one] => one.clone(),
                    _ => format!("({})", written.join(", ")),
                };
                // The select's own columns, not those of the query around
                // it: a write has no joins, so they are plain.
                let before = self.source.replace(None);
                let inner = if self.d.locks_chosen() && !select.order.is_empty() {
                    self.select_key(&with_one_order(select, values))
                } else {
                    self.select_key(select)
                };
                self.source.replace(before);
                let inner = self.d.chosen(&inner?, values.len(), *whole);
                format!("{value} in ({inner})")
            }
        })
    }
}

/// `select`, whose sort goes on with the `keys` of the table it reads, so
/// that it leaves no two rows equal: two writes at once then lock the rows
/// they both choose in one order (D482). In the direction of its last key, so
/// that an index of the sort that ends with the key serves it both ways.
///
/// Only for a sort of the program. A limit alone takes the rows as the
/// database finds them: sorted by the key, Postgres may go through the whole
/// table in the order of the key, as it takes the rows it looks for to be
/// spread evenly over it, though the jobs that are still to be done are at
/// its end. One of two writes that wait for each other then is run again
/// (D485).
fn with_one_order(select: &Select, keys: &[Expr]) -> Select {
    let mut select = select.clone();
    let mut read = &mut select;
    while let From::Select(inner, _) = &mut read.from {
        read = inner;
    }
    let desc = read.order.last().is_some_and(|o| o.desc);
    for key in keys {
        if !read.order.iter().any(|o| o.expr == *key) {
            read.order.push(Order {
                expr: key.clone(),
                desc,
                nullable: false,
                bytes: false,
                truth: false,
            });
        }
    }
    select
}

fn written(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Rem => "%",
        BinaryOp::Eq => "=",
        BinaryOp::Ne => "<>",
        BinaryOp::Lt => "<",
        BinaryOp::Le => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Ge => ">=",
        BinaryOp::And => "and",
        BinaryOp::Or => "or",
    }
}

/// Whether a column `select` gives may have the name of one of its sort keys
/// without being it. With names of their own (`aliased`), that is seen.
/// Without, a column has its own name, but what is worked out has one the
/// database chooses: in Postgres `lower("title")` is called `lower`.
fn names_other_columns(select: &Select, aliased: bool) -> bool {
    let leaves = select.row.leaves();
    if !aliased {
        return leaves.iter().any(|(_, expr, kind)| {
            !matches!(expr, Expr::Column(_) | Expr::Joined { .. }) || kind.base == Base::Date
        });
    }
    let mut given = (leaves.iter().map(|(name, expr, _)| (name.as_str(), *expr)))
        .chain((select.hidden.iter()).map(|(expr, name)| (name.as_str(), expr)));
    given.any(|(name, expr)| {
        select.order.iter().any(|o| match &o.expr {
            Expr::Column(key) => name.eq_ignore_ascii_case(key) && *expr != o.expr,
            _ => false,
        })
    })
}

/// The type of `expr` when it is a number written in the query.
fn number(expr: &Expr) -> Option<Base> {
    match expr {
        Expr::Literal(Literal::Int(_)) => Some(Base::Int),
        Expr::Literal(Literal::Float(_)) => Some(Base::Float),
        Expr::Unary(UnaryOp::Neg, value) => number(value),
        _ => None,
    }
}

/// Whether `expr` is a string made from no column, which would compare in
/// the order of the database's language.
fn free_text(expr: &Expr) -> bool {
    match expr {
        Expr::Literal(Literal::String(_)) | Expr::Param(_, Base::String) | Expr::UuidText(_) => {
            true
        }
        Expr::Func {
            func: Func::Lower,
            args,
            ..
        } => args.iter().all(free_text),
        _ => false,
    }
}

fn literal_of(literal: &Literal) -> super::Literal {
    match literal {
        Literal::Int(n) => super::Literal::Int(*n),
        Literal::Float(x) => super::Literal::Float(*x),
        Literal::String(s) => super::Literal::String(s.clone()),
        Literal::Bool(b) => super::Literal::Bool(*b),
    }
}
