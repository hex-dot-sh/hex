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

// A text may have parts that are only known when it runs, each of which
// `Query.textOf` and `Query.chosen` (`lib/hex/Query.hex`) fill in. Such a
// text begins with a `HOLE`, so that the others are run as they are.

/// Around what the query of a value ([`From::Value`]) decides, whose fields
/// [`FIELD`] parts. The first says what it is:
///
/// - `keys`, from, to, prefix: the columns with the value's sort keys, named
///   by their number after the prefix, each given again with its number from
///   `to` on ([`sort_key`]);
/// - `order`, lead, from, prefix: the same as the keys of `order by`, after
///   `lead` when there is one;
/// - `uuid`, leaf, no, yes: one of two texts, `yes` when that leaf is a UUID;
/// - `ways`: how the value's sort keys go ([`PART`]).
pub const HOLE: char = '\u{4}';
pub const FIELD: char = '\u{5}';
/// Around one of two texts, which [`OR`] parts, after the number of a
/// parameter: the first when it is NULL. It may stand in a [`HOLE`].
pub const CHOICE: char = '\u{6}';
pub const OR: char = '\u{7}';
/// Parts the text of a query put inside another ([`write_inner`]) from how
/// each of its sort keys goes (` desc`, each with a `;` after it), and that
/// from the numbers of its leaves that are UUIDs (`,0,3,`).
pub const PART: char = '\u{8}';

/// The characters that no literal in the text of a query has.
pub const HOLES: [char; 8] = [INNER, PARAM_START, PARAM_END, HOLE, FIELD, CHOICE, OR, PART];

/// What the name of a column begins with that has a UUID as it is, beside the
/// text of it: then the number of its leaf.
const UUID: &str = "#uuid.";

/// `text`, which begins with a [`HOLE`] when it has parts to fill in.
fn marked(text: String) -> String {
    if text.contains([HOLE, CHOICE]) {
        format!("{HOLE}{text}")
    } else {
        text
    }
}

/// The SQL of `query` in `dialect`.
pub fn write(dialect: &dyn Dialect, query: &Query) -> Out {
    written_query(dialect, query).map(marked)
}

fn written_query(dialect: &dyn Dialect, query: &Query) -> Out {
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
/// (T181), with each parameter's number between [`PARAM_START`] and
/// [`PARAM_END`]: its columns named by the paths of its row's leaves, then
/// its sort keys ([`sort_key`]) and its UUIDs as they are, and after the text
/// what the query around it has to know of these ([`PART`]). That one sorts
/// by the keys: a select without a limit leaves the sort to it, so that the
/// database takes the two for one, and uses an index for both (D486). A query
/// that writes rows cannot be inside another, and has no such text: it is
/// empty.
pub fn write_inner(dialect: &dyn Dialect, query: &Query) -> Out {
    let w = Writer::new(dialect, true);
    let alone = |value: String| {
        let name = dialect.quote("value");
        format!("select ({value}) as {name}{PART}{PART},")
    };
    Ok(marked(match query {
        Query::Rows(select) => w.inner(select)?,
        Query::Count(select) => alone(w.count(select)?),
        Query::Exists(select) => {
            let inner = w.body("1", select, true, false)?;
            alone(dialect.exists(&inner))
        }
        Query::Write(_) => String::new(),
    }))
}

/// Whether the text of `query` is put together when it runs: it is built
/// on the query of a value (T181).
pub fn is_built_on_value(query: &Query) -> bool {
    fn select(s: &Select) -> bool {
        match &s.from {
            From::Value { .. } => true,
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
    /// The name of the `from` of the select being written, and those of its
    /// columns that may be UUIDs when it is the query of a value
    /// ([`From::Value`]).
    value: std::cell::RefCell<(String, Vec<(String, usize)>)>,
    /// What a filter of the select being written has as not NULL.
    there: std::cell::RefCell<Vec<Expr>>,
}

impl<'d> Writer<'d> {
    fn new(d: &'d dyn Dialect, holes: bool) -> Writer<'d> {
        Writer {
            d,
            holes,
            source: std::cell::RefCell::new(None),
            value: std::cell::RefCell::default(),
            there: std::cell::RefCell::new(Vec::new()),
        }
    }

    /// `f`, with the columns of `select`'s `from` written with its name
    /// when it has joins.
    fn scoped<T>(&self, select: &Select, f: impl FnOnce() -> T) -> T {
        let name = (!select.joins.is_empty()).then(|| select.from.name().to_string());
        let texts = match &select.from {
            From::Value { texts, .. } => texts.clone(),
            _ => Vec::new(),
        };
        let before = self.source.replace(name);
        let value = (select.from.name().to_string(), texts);
        let value_before = self.value.replace(value);
        let out = f();
        self.source.replace(before);
        self.value.replace(value_before);
        out
    }

    /// The leaf of the query of a value that `expr` is, when it is one that
    /// may be a UUID there.
    fn value_text(&self, expr: &Expr) -> Option<usize> {
        let value = self.value.borrow();
        let column = match expr {
            Expr::Column(column) => column,
            Expr::Joined { alias, column } if *alias == value.0 => column,
            _ => return None,
        };
        self.d.is_uuid("")?;
        (value.1.iter())
            .find(|(name, _)| name == column)
            .map(|(_, leaf)| *leaf)
    }

    /// The `leaf` of the query of a value, as the UUID it is.
    fn value_uuid(&self, leaf: usize) -> Expr {
        Expr::Joined {
            alias: self.value.borrow().0.clone(),
            column: format!("{UUID}{leaf}"),
        }
    }

    /// `no`, or `yes` when the `leaf` of the query of a value is a UUID.
    fn if_uuid(&self, leaf: usize, no: &str, yes: &str) -> String {
        format!("{HOLE}uuid{FIELD}{leaf}{FIELD}{no}{FIELD}{yes}{HOLE}")
    }

    /// What the sort keys of the query of a value are written with, up to
    /// their number, also where a select between gives them on:
    /// `"q1"."#order.`.
    fn value_keys(&self) -> String {
        format!("{}.\"{SORT_KEY}", self.d.quote(&self.value.borrow().0))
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
            for (i, (expr, alias)) in select.hidden.iter().enumerate() {
                match expr {
                    Expr::ValueKeys(from) => self.given_keys(&mut columns, *from, i),
                    _ => columns.push(self.column(expr, self.expr(expr)?, alias, true)),
                }
            }
            Ok(columns)
        })
    }

    /// Adds the sort keys of the query of a value to `columns`, from the
    /// number `from` on, each named as a key from `to` on. There may be none.
    fn given_keys(&self, columns: &mut Vec<String>, from: usize, to: usize) {
        let prefix = self.value_keys();
        let hole = format!("{HOLE}keys{FIELD}{from}{FIELD}{to}{FIELD}{prefix}{HOLE}");
        match columns.last_mut() {
            Some(last) => last.push_str(&hole),
            None => columns.push(format!("1{hole}")),
        }
    }

    /// `select` inside a query built on it, as [`write_inner`] says.
    fn inner(&self, select: &Select) -> Out {
        let uuids = self.d.is_uuid("").is_some();
        // A UUID is a `string` to the program, so text to the query
        // around it.
        let leaves = select.row.leaves();
        let mut kinds = leaves.iter().map(|(_, _, kind)| &kind.base);
        let mut texts = Select {
            row: select.row.map_leaves(&mut |_, e| match kinds.next() {
                Some(Base::Uuid) => Expr::UuidText(Box::new(e.clone())),
                _ => e.clone(),
            }),
            ..select.clone()
        };
        let mut columns = self.columns(&texts, true)?;
        // A value's keys are the last, so they go at the end.
        let mut value_keys = None;
        let mut ways = String::new();
        self.scoped(select, || {
            for (i, o) in select.order.iter().enumerate() {
                if let Expr::ValueKeys(from) = o.expr {
                    value_keys = Some((from, i));
                    ways.push_str(&format!("{HOLE}ways{HOLE}"));
                    continue;
                }
                let name = self.d.quote(&sort_key(i));
                columns.push(format!("{} as {name}", self.sorts_by(select, o, false)?));
                ways.push_str(&format!("{};", way(o)));
            }
            Ok(())
        })?;
        let mut numbers = ",".to_string();
        self.scoped(select, || {
            for (i, (path, expr, kind)) in leaves.iter().enumerate() {
                let name = self.d.quote(&format!("{UUID}{i}"));
                // The query around it only asks whether a row is there.
                if path.ends_with('?') {
                    continue;
                }
                if uuids && kind.base == Base::Uuid {
                    columns.push(format!("{} as {name}", self.expr(expr)?));
                    numbers.push_str(&format!("{i},"));
                } else if let Some(leaf) = self.value_text(expr) {
                    let column = self.expr(&self.value_uuid(leaf))?;
                    let yes = format!(", {column} as {name}");
                    let hole = self.if_uuid(leaf, "", &yes);
                    columns.last_mut().expect("its text").push_str(&hole);
                    numbers.push_str(&self.if_uuid(leaf, "", &format!("{i},")));
                }
            }
            if let Some((from, to)) = value_keys {
                self.given_keys(&mut columns, from, to);
            }
            Ok(())
        })?;
        if select.limit.is_none() && select.offset.is_none() {
            texts.order.clear();
        }
        // The keys and the UUIDs have names that a key of `from` may have too:
        // one that a limit inside it gave, or a column that the program named
        // so.
        let hides = names_other_columns(&texts, true)
            || texts.order.iter().any(|o| match &o.expr {
                Expr::Column(key) => [SORT_KEY, UUID].iter().any(|of_inner| {
                    (key.get(..of_inner.len()))
                        .is_some_and(|start| start.eq_ignore_ascii_case(of_inner))
                }),
                _ => false,
            });
        let text = self.body(&columns.join(", "), &texts, true, hides)?;
        Ok(format!("{text}{PART}{ways}{PART}{numbers}"))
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
            From::Value { name, .. } => format!("({INNER}) as {}", self.d.quote(name)),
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
            sql.push_str(&self.order_by(select, hides)?);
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

    /// ` order by` and the sort keys of `select`, in Hex's order, or nothing;
    /// `whole` writes a column with the name of the `from` it is of.
    fn order_by(&self, select: &Select, whole: bool) -> Out {
        let mut sql = String::new();
        for o in &select.order {
            let lead = if sql.is_empty() { " order by " } else { ", " };
            if let Expr::ValueKeys(from) = o.expr {
                let prefix = self.value_keys();
                sql.push_str(&format!(
                    "{HOLE}order{FIELD}{lead}{FIELD}{from}{FIELD}{prefix}{HOLE}"
                ));
                continue;
            }
            let key = self.sorts_by(select, o, whole)?;
            sql.push_str(&format!("{lead}{key}{}", way(o)));
        }
        Ok(sql)
    }

    /// What `o`, a sort key of `select`, sorts by.
    fn sorts_by(&self, select: &Select, o: &Order, whole: bool) -> Out {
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
        // UUIDs sort as the texts of them do.
        if let Some(leaf) = self.value_text(&o.expr) {
            let uuid = self.expr(&self.value_uuid(leaf))?;
            key = self.if_uuid(leaf, &key, &uuid);
        }
        Ok(key)
    }

    /// ` where` and `filters`, all of which must hold, or nothing.
    fn filters(&self, filters: &[Expr]) -> Out {
        if filters.is_empty() {
            return Ok(String::new());
        }
        let mut there = Vec::new();
        filters.iter().for_each(|f| not_null(f, &mut there));
        let before = self.there.replace(there);
        let parts = (filters.iter())
            .map(|f| match filters {
                [_] => self.condition(f),
                _ => self.condition_operand(f),
            })
            .collect::<Result<Vec<_>, _>>();
        self.there.replace(before);
        Ok(format!(" where {}", parts?.join(" and ")))
    }

    /// `expr` as the condition that chooses rows, where NULL chooses as few
    /// as false does, in the form with which an index finds them.
    fn condition(&self, expr: &Expr) -> Out {
        match expr {
            Expr::Binary(op @ (BinaryOp::And | BinaryOp::Or), a, b) => Ok(format!(
                "{} {} {}",
                self.condition_operand(a)?,
                written(*op),
                self.condition_operand(b)?
            )),
            Expr::Column(_) | Expr::Joined { .. } => {
                let column = self.expr(expr)?;
                Ok(self.d.holds(&column, true).unwrap_or(column))
            }
            Expr::Unary(UnaryOp::Not, value)
                if matches!(**value, Expr::Column(_) | Expr::Joined { .. }) =>
            {
                match self.d.holds(&self.expr(value)?, false) {
                    Some(written) => Ok(written),
                    None => self.expr(expr),
                }
            }
            Expr::Same {
                negated: false,
                both: false,
                a,
                b,
            } => self.condition(&Expr::Binary(BinaryOp::Eq, a.clone(), b.clone())),
            // With a choice, as a plan made for any value of a parameter that
            // may be NULL uses no index (D486).
            Expr::Same {
                negated: false,
                a,
                b,
                both: true,
            } if !self.d.same_by_index() => match (&**a, &**b) {
                (Expr::Param(n, _), other) | (other, Expr::Param(n, _)) => self.choice(
                    *n,
                    &both_null(other, &Expr::Param(*n, Base::String)),
                    &Expr::Binary(BinaryOp::Eq, a.clone(), b.clone()),
                ),
                _ => self.expr(expr),
            },
            Expr::Ordered {
                op,
                a,
                b,
                a_null,
                b_null,
            } => self.ordered(*op, a, b, *a_null, *b_null),
            _ => match self.either_uuid(expr, true)? {
                Some(written) => Ok(written),
                None => self.plain(expr, true),
            },
        }
    }

    /// One of two conditions, by whether the parameter `n` is NULL.
    fn choice(&self, n: usize, null: &Expr, some: &Expr) -> Out {
        let (null, some) = (self.condition(null)?, self.condition(some)?);
        Ok(format!("{CHOICE}{}{OR}{null}{OR}{some}{CHOICE}", n + 1))
    }

    /// `a op b` as the condition that chooses rows ([`Expr::Ordered`]): the
    /// plain comparison, which bounds an index, and the rows with NULL only
    /// where they may be chosen.
    fn ordered(&self, op: BinaryOp, a: &Expr, b: &Expr, a_null: bool, b_null: bool) -> Out {
        let there = |e: &Expr| self.there.borrow().contains(e);
        let (a_null, b_null) = (a_null && !there(a), b_null && !there(b));
        let is = |e: &Expr, negated: bool| Expr::IsNull {
            negated,
            value: Box::new(e.clone()),
        };
        // Of two parameters no index knows anything.
        let given = |e: &Expr, other: &Expr| match (e, other) {
            (_, Expr::Param(..)) => None,
            (Expr::Param(n, _), _) => Some(*n),
            _ => None,
        };
        let ordered = |a_null, b_null| match a_null || b_null {
            true => Expr::Ordered {
                op,
                a: Box::new(a.clone()),
                b: Box::new(b.clone()),
                a_null,
                b_null,
            },
            false => Expr::Binary(op, Box::new(a.clone()), Box::new(b.clone())),
        };
        if let (true, Some(n)) = (b_null, given(b, a)) {
            // No value is below NULL, and every one is as high.
            let null = match op {
                BinaryOp::Lt => is(b, true),
                BinaryOp::Le => both_null(a, b),
                BinaryOp::Gt => and(is(a, true), is(b, false)),
                _ => is(b, false),
            };
            return self.choice(n, &null, &ordered(a_null, false));
        }
        if let (true, Some(n)) = (a_null, given(a, b)) {
            let null = match op {
                BinaryOp::Lt => and(is(a, false), is(b, true)),
                BinaryOp::Le => is(a, false),
                BinaryOp::Gt => is(a, true),
                _ => both_null(a, b),
            };
            return self.choice(n, &null, &ordered(false, b_null));
        }
        let null = match op {
            BinaryOp::Lt if a_null && b_null => Some(and(is(a, false), is(b, true))),
            BinaryOp::Gt if a_null && b_null => Some(and(is(b, false), is(a, true))),
            BinaryOp::Lt | BinaryOp::Le => a_null.then(|| is(a, false)),
            _ => b_null.then(|| is(b, false)),
        };
        let values = ordered(false, false);
        match null {
            Some(null) => self.condition(&Expr::Binary(
                BinaryOp::Or,
                Box::new(null),
                Box::new(values),
            )),
            None => self.condition(&values),
        }
    }

    fn condition_operand(&self, expr: &Expr) -> Out {
        match expr {
            Expr::Binary(..) | Expr::Same { .. } | Expr::Ordered { .. } => {
                Ok(format!("({})", self.condition(expr)?))
            }
            Expr::Column(_) | Expr::Joined { .. } | Expr::Unary(UnaryOp::Not, _) => {
                let (written, plain) = (self.condition(expr)?, self.expr(expr)?);
                if written == plain {
                    self.operand(expr)
                } else {
                    Ok(format!("({written})"))
                }
            }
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
                        (Expr::Param(..), Some(default)) => {
                            // None of the characters that mark holes, which
                            // only a text has: `'a' || chr(6) || 'b'`.
                            let apart = |text: String, hole: &char| {
                                let part = format!("' || {} || '", self.d.character(*hole));
                                text.replace(*hole, &part)
                            };
                            let default = HOLES.iter().fold(default, apart);
                            format!("coalesce({value}, {default})")
                        }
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

    /// The comparison `expr` of a parameter, or of NULL, with a column of the
    /// query of a value that may be a UUID there: as texts, or as the UUIDs
    /// they are, which an index finds (D486).
    fn either_uuid(&self, expr: &Expr, choosing: bool) -> Result<Option<String>, Unsupported> {
        if let Expr::IsNull { negated, value } = expr {
            let Some(leaf) = self.value_text(value) else {
                return Ok(None);
            };
            let uuid = Expr::IsNull {
                negated: *negated,
                value: Box::new(self.value_uuid(leaf)),
            };
            let (no, yes) = (self.plain(expr, choosing)?, self.plain(&uuid, choosing)?);
            return Ok(Some(self.if_uuid(leaf, &no, &yes)));
        }
        let (Expr::Binary(_, a, b) | Expr::Same { a, b, .. }) = expr else {
            return Ok(None);
        };
        let (leaf, n, first) = match (&**a, &**b) {
            (column, Expr::Param(n, Base::String)) => (self.value_text(column), n, true),
            (Expr::Param(n, Base::String), column) => (self.value_text(column), n, false),
            _ => return Ok(None),
        };
        let Some(leaf) = leaf else {
            return Ok(None);
        };
        let uuid = Box::new(self.value_uuid(leaf));
        let text = Box::new(Expr::Param(*n, Base::Uuid));
        let (left, right) = if first { (uuid, text) } else { (text, uuid) };
        let yes = match expr {
            Expr::Same { negated, both, .. } => Expr::Same {
                negated: *negated,
                a: left,
                b: right,
                both: *both,
            },
            Expr::Binary(op, ..) => Expr::Binary(*op, left, right),
            _ => return Ok(None),
        };
        let (no, yes) = (self.plain(expr, choosing)?, self.plain(&yes, choosing)?);
        Ok(Some(self.if_uuid(leaf, &no, &yes)))
    }

    fn expr(&self, expr: &Expr) -> Out {
        match self.either_uuid(expr, false)? {
            Some(written) => Ok(written),
            None => self.plain(expr, false),
        }
    }

    /// `expr`, where a column of the query of a value is what it is to the
    /// program.
    fn plain(&self, expr: &Expr, choosing: bool) -> Out {
        if let Some(written) = self.with_uuid(expr, choosing)? {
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
            Expr::Same { negated, a, b, .. } => {
                self.d.same(&self.operand(a)?, &self.operand(b)?, *negated)
            }
            Expr::Ordered {
                op,
                a,
                b,
                a_null,
                b_null,
            } => self.expr(&ordered_in_full(*op, a, b, *a_null, *b_null))?,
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
            // Only among the columns and the sort keys, which see to it.
            Expr::ValueKeys(_) => String::new(),
            Expr::CountAll => "count(*)".to_string(),
            Expr::AtLeastZero(value) => self.d.at_least_zero(&self.expr(value)?),
            Expr::UuidText(value) => self.d.uuid_text(&self.operand(value)?),
            Expr::AsUuid(value) => {
                let text = self.d.as_uuid(&self.operand(value)?);
                match self.value_text(value) {
                    // The query inside gives it as the UUID it is (D486).
                    Some(leaf) => self.if_uuid(leaf, &text, &self.expr(&self.value_uuid(leaf))?),
                    None => text,
                }
            }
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
                    self.select_key(&with_one_order(select))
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

/// `select`, whose row is the key of a table, with that key at the end of
/// each sort in it, so that it leaves no two rows equal: two writes at once
/// then lock the rows they both choose in one order (D482). In the direction
/// of the last key of the sort, so that an index of it that ends with the key
/// serves it both ways.
///
/// Only for a sort of the program. A limit alone takes the rows as the
/// database finds them, also inside a select that sorts: sorted by the key,
/// Postgres may go through the whole table in the order of the key, as it
/// takes the rows it looks for to be spread evenly over it, though the jobs
/// that are still to be done are at its end. One of two writes that wait for
/// each other then is run again (D485, D486).
fn with_one_order(select: &Select) -> Select {
    let mut select = select.clone();
    let mut keys: Vec<Expr> = (select.row.leaves().into_iter())
        .map(|(_, expr, _)| expr.clone())
        .collect();
    let mut read = &mut select;
    loop {
        if let Some(last) = read.order.last() {
            let desc = last.desc;
            for key in &keys {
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
        }
        let From::Select(inner, _) = &mut read.from else {
            return select;
        };
        // The key as the select inside has it.
        let leaves = inner.row.leaves();
        keys = (keys.iter())
            .filter_map(|key| {
                let of = |name: &str| *key == Expr::Column(name.to_string());
                let found = leaves.iter().find(|(name, _, _)| of(name));
                found.map(|(_, expr, _)| (*expr).clone())
            })
            .collect();
        read = inner;
    }
}

/// Which way a sort by `o` goes, after its key.
fn way(o: &Order) -> String {
    // `None` sorts before any value, as in Hex.
    let nulls = match (o.nullable, o.desc) {
        (false, _) => "",
        (true, true) => " nulls last",
        (true, false) => " nulls first",
    };
    format!("{}{nulls}", if o.desc { " desc" } else { "" })
}

fn and(a: Expr, b: Expr) -> Expr {
    Expr::Binary(BinaryOp::And, Box::new(a), Box::new(b))
}

fn both_null(a: &Expr, b: &Expr) -> Expr {
    let null = |e: &Expr| Expr::IsNull {
        negated: false,
        value: Box::new(e.clone()),
    };
    and(null(a), null(b))
}

/// Adds the columns that are not NULL in a row that the filter `filter`
/// chooses, and that [`Writer::condition`] writes so that NULL chooses none:
/// what else it says of them needs no form for NULL then.
fn not_null(filter: &Expr, out: &mut Vec<Expr>) {
    let found = match filter {
        Expr::Binary(BinaryOp::And, a, b) => {
            not_null(a, out);
            not_null(b, out);
            return;
        }
        Expr::IsNull {
            negated: true,
            value,
        } => value,
        Expr::Ordered {
            op: BinaryOp::Gt | BinaryOp::Ge,
            a,
            b_null: false,
            ..
        } => a,
        Expr::Ordered {
            op: BinaryOp::Lt | BinaryOp::Le,
            b,
            a_null: false,
            ..
        } => b,
        _ => return,
    };
    if matches!(**found, Expr::Column(_) | Expr::Joined { .. }) {
        out.push((**found).clone());
    }
}

/// [`Expr::Ordered`] as a value, which is never NULL, so that `!` of it is
/// what Hex gives: each part is false or true.
fn ordered_in_full(op: BinaryOp, a: &Expr, b: &Expr, a_null: bool, b_null: bool) -> Expr {
    let is = |e: &Expr, nullable: bool, negated: bool| {
        nullable.then(|| Expr::IsNull {
            negated,
            value: Box::new(e.clone()),
        })
    };
    let all = |parts: Vec<Option<Expr>>| parts.into_iter().flatten().reduce(and).expect("a part");
    let plain = Expr::Binary(op, Box::new(a.clone()), Box::new(b.clone()));
    // `x is null` is `None` when `x` cannot be NULL (false); `x is not
    // null` is `None` then too (true, so left out of an `and`).
    let (a_is, a_some) = (is(a, a_null, false), is(a, a_null, true));
    let (b_is, b_some) = (is(b, b_null, false), is(b, b_null, true));
    let both = all(vec![a_some.clone(), b_some.clone(), Some(plain.clone())]);
    let (none_part, value_part) = match op {
        // `None < Some`, and two values compared when both are there.
        BinaryOp::Lt => (a_is.map(|n| all(vec![Some(n), b_some])), both),
        BinaryOp::Le => (a_is, all(vec![b_some, Some(plain)])),
        BinaryOp::Gt => (b_is.map(|n| all(vec![Some(n), a_some])), both),
        _ => (b_is, all(vec![a_some, Some(plain)])),
    };
    match none_part {
        Some(none) => Expr::Binary(BinaryOp::Or, Box::new(none), Box::new(value_part)),
        None => value_part,
    }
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
