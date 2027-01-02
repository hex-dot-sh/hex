//! A query as a tree without a dialect (D140 point 5, T180): what the
//! lambdas of `Query.*` were read into when checking types, and what each
//! dialect writes as SQL when the program is built ([`super::sql`]).

use crate::reflect::lambda::NodeId;

/// A query: its select, and what it gives.
#[derive(Clone, Debug, PartialEq)]
pub enum Query {
    /// The rows of the select.
    Rows(Select),
    /// How many rows the select has: one row, one `int`. Its own row is
    /// empty: no column of it is read.
    Count(Select),
    /// Whether the select has a row: one row, one `bool`. Its own row is
    /// empty, too.
    Exists(Select),
    /// Rows written to a table (T182), and those rows given back.
    Write(Write),
}

/// `insert`, `update` or `delete` on one table (T182).
#[derive(Clone, Debug, PartialEq)]
pub struct Write {
    pub table: String,
    pub action: Action,
    /// The rows `update` and `delete` write: all must hold.
    pub filters: Vec<Expr>,
    /// The rows written, given back as the table's row (`returning`); none
    /// for `Query.run`, which only counts them.
    pub returning: Option<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// One row, by column: a column whose value is [`Expr::Null`] is left
    /// out, so the database fills it in.
    Insert(Vec<Insert>),
    /// The columns changed, with their new values, in order.
    Update(Vec<(String, Expr)>),
    Delete,
}

/// A column of an inserted row.
#[derive(Clone, Debug, PartialEq)]
pub struct Insert {
    pub column: super::table::Column,
    /// Its value: when the column has a default and the value may be
    /// NULL (an optional field of the insert type), NULL means the
    /// default.
    pub value: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Select {
    pub from: From,
    /// The tables `Query.find` looks rows up in (T181), joined to `from`
    /// in order. With any, a column of `from` is written with its name.
    pub joins: Vec<Join>,
    /// What each row is: its leaves, in order, are the columns.
    pub row: Row,
    /// Columns the select gives besides the row's, for a select around it
    /// to sort by (see [`super::lambdas`]).
    pub hidden: Vec<(Expr, String)>,
    /// All must hold.
    pub filters: Vec<Expr>,
    /// The first sorts first.
    pub order: Vec<Order>,
    pub limit: Option<Expr>,
    pub offset: Option<Expr>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum From {
    Table(String),
    /// A select inside, with the name it is given.
    Select(Box<Select>, String),
    /// The query of a value the program built (T181), with the name it is
    /// given: its text is put in when the query runs ([`super::sql`]).
    /// Its columns are named by the paths of the row's leaves, and it gives
    /// its sort keys too ([`Expr::ValueKeys`]).
    Value {
        name: String,
        /// The columns that are strings, each with the index of its leaf:
        /// the query may have a UUID there (see [`super::sql`]).
        texts: Vec<(String, usize)>,
    },
}

impl From {
    /// The name the columns of `from` are written with beside a join.
    pub fn name(&self) -> &str {
        match self {
            From::Table(name) | From::Select(_, name) | From::Value { name, .. } => name,
        }
    }
}

/// What the names of the sort keys of a select inside another begin with. No
/// field has a `#` in its name, so no column of a row has one of these; a
/// column of a table may, by `@column`.
pub const SORT_KEY: &str = "#order.";

/// The name of the `i`th sort key of a select inside another, one of its
/// [`Select::hidden`] columns.
pub fn sort_key(i: usize) -> String {
    format!("{SORT_KEY}{i}")
}

/// The longest name Postgres keeps, in bytes; it cuts a longer one.
const LONGEST_NAME: usize = 63;

/// The names of the columns with `paths`, each its path, unless a database
/// could take it for another's: SQLite does not tell the case of ASCII
/// letters apart, and Postgres cuts a long name. Such a column has a number.
fn column_names(paths: Vec<String>) -> Vec<String> {
    let mut taken = std::collections::HashSet::new();
    (paths.into_iter().enumerate())
        .map(|(i, path)| {
            let own = path.len() <= LONGEST_NAME && taken.insert(path.to_ascii_lowercase());
            if own {
                path
            } else {
                format!("#{i}")
            }
        })
        .collect()
}

/// A table joined to a select by `Query.find` (T181): at most one row of
/// it for each row of the select, found by its key.
#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    /// `inner join` when the row is always there: a required column that
    /// references the key. Otherwise `left join`.
    pub inner: bool,
    pub table: String,
    /// The name its columns are written with: `j1`.
    pub alias: String,
    pub on: Expr,
}

/// A row: a value of a column type, or a record or a tuple of rows.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Leaf(Expr, Kind),
    Record(Vec<(String, Row)>),
    Tuple(Vec<Row>),
    /// A row that may be missing, an `option` of a record (T181): the row
    /// `Query.find` looked up. Its first column, `present`, is NULL when
    /// the row is missing, then the columns of `row`.
    Optional {
        present: Expr,
        kind: Kind,
        row: Box<Row>,
    },
}

/// The path of the column that says whether the row at `path` is there.
fn present_path(path: &str) -> String {
    format!("{path}?")
}

impl Row {
    /// Each leaf with the name of its column in a select inside another,
    /// its path (`user.name`; see [`column_names`]), in order.
    pub fn leaves(&self) -> Vec<(String, &Expr, &Kind)> {
        let mut out = Vec::new();
        self.collect("", &mut out);
        let names = column_names(out.iter().map(|(path, _, _)| path.clone()).collect());
        (names.into_iter().zip(out))
            .map(|(name, (_, expr, kind))| (name, expr, kind))
            .collect()
    }

    fn collect<'a>(&'a self, path: &str, out: &mut Vec<(String, &'a Expr, &'a Kind)>) {
        let join = |name: &str| {
            if path.is_empty() {
                name.to_string()
            } else {
                format!("{path}.{name}")
            }
        };
        match self {
            Row::Leaf(expr, kind) => {
                let name = if path.is_empty() { "value" } else { path };
                out.push((name.to_string(), expr, kind));
            }
            Row::Record(fields) => {
                for (name, row) in fields {
                    row.collect(&join(name), out);
                }
            }
            Row::Tuple(items) => {
                for (i, row) in items.iter().enumerate() {
                    row.collect(&join(&i.to_string()), out);
                }
            }
            Row::Optional { present, kind, row } => {
                out.push((present_path(path), present, kind));
                row.collect(path, out);
            }
        }
    }

    /// Whether a part of it may be missing ([`Row::Optional`]).
    pub fn has_optional(&self) -> bool {
        match self {
            Row::Leaf(..) => false,
            Row::Record(fields) => fields.iter().any(|(_, row)| row.has_optional()),
            Row::Tuple(items) => items.iter().any(Row::has_optional),
            Row::Optional { .. } => true,
        }
    }

    /// The same row with each leaf's expression replaced, by what `f` gives
    /// for the name of its column (as [`Row::leaves`] has it) and it.
    pub fn map_leaves(&self, f: &mut dyn FnMut(&str, &Expr) -> Expr) -> Row {
        let mut names = self.leaves().into_iter().map(|(name, _, _)| name);
        self.map_next(&mut |expr| f(&names.next().expect("a name for each leaf"), expr))
    }

    /// The leaves in the order of [`Row::collect`].
    fn map_next(&self, f: &mut dyn FnMut(&Expr) -> Expr) -> Row {
        match self {
            Row::Leaf(expr, kind) => Row::Leaf(f(expr), kind.clone()),
            Row::Record(fields) => Row::Record(
                (fields.iter())
                    .map(|(name, row)| (name.clone(), row.map_next(f)))
                    .collect(),
            ),
            Row::Tuple(items) => Row::Tuple(items.iter().map(|row| row.map_next(f)).collect()),
            Row::Optional { present, kind, row } => {
                let present = f(present);
                Row::Optional {
                    present,
                    kind: kind.clone(),
                    row: Box::new(row.map_next(f)),
                }
            }
        }
    }

    fn each_param(&mut self, f: &mut dyn FnMut(&mut usize)) {
        match self {
            Row::Leaf(expr, _) => expr.each_param(f),
            Row::Record(fields) => fields.iter_mut().for_each(|(_, row)| row.each_param(f)),
            Row::Tuple(items) => items.iter_mut().for_each(|row| row.each_param(f)),
            Row::Optional { present, row, .. } => {
                present.each_param(f);
                row.each_param(f);
            }
        }
    }
}

/// The type of a leaf, as far as SQL cares.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub base: Base,
    /// `option`: NULL is `None`.
    pub nullable: bool,
    /// An `option` that is written as `Some(...)`, so it is never NULL.
    pub there: bool,
}

impl Kind {
    pub fn new(base: Base, nullable: bool) -> Kind {
        Kind {
            base,
            nullable,
            there: false,
        }
    }

    pub fn may_be_null(&self) -> bool {
        self.nullable && !self.there
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Base {
    Int,
    Float,
    String,
    Bool,
    Bytes,
    Date,
    /// A `string` holding a UUID, which Postgres stores as `uuid`.
    Uuid,
    /// A variant without payloads, stored as the name of its constructor,
    /// with the constructors in order.
    Enum(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub expr: Expr,
    pub desc: bool,
    /// Whether the key may be NULL, which Hex sorts before any value.
    pub nullable: bool,
    /// Whether it is a string, sorted by bytes.
    pub bytes: bool,
    /// Whether it is a `bool`.
    pub truth: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// A column of the select's `from`.
    Column(String),
    /// A column of a table joined by `Query.find` (T181), by the join's
    /// alias.
    Joined {
        alias: String,
        column: String,
    },
    /// A parameter, by its index among the query's, with the type of its
    /// value, which a dialect may write (Postgres cannot always tell it).
    Param(usize, Base),
    Literal(Literal),
    Null,
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    /// `==` (or `!=`, when `negated`) where NULL equals NULL, as `None`
    /// equals `None` in Hex. `both` when each of them may be NULL.
    Same {
        negated: bool,
        a: Box<Expr>,
        b: Box<Expr>,
        both: bool,
    },
    /// `<`, `<=`, `>` or `>=`, where NULL is below any value, as `None` is in
    /// Hex: `a_null` and `b_null` when `a` and `b` may be NULL, one of them
    /// at least.
    Ordered {
        op: BinaryOp,
        a: Box<Expr>,
        b: Box<Expr>,
        a_null: bool,
        b_null: bool,
    },
    /// `is null` (or `is not null`).
    IsNull {
        negated: bool,
        value: Box<Expr>,
    },
    /// A function SQL has a form for, written by each dialect, which may
    /// lack it: the error then points at `at`.
    Func {
        func: Func,
        args: Vec<Expr>,
        at: NodeId,
    },
    /// The index of a constructor of a variant stored by name, to compare
    /// and sort in the order of the constructors.
    Rank {
        value: Box<Expr>,
        constructors: Vec<String>,
    },
    /// The sort keys of the query of a value ([`From::Value`]), as many as it
    /// has when it runs, last in the sort of the query around it: the columns
    /// of [`sort_key`] from this one on.
    ValueKeys(usize),
    /// `count(*)`.
    CountAll,
    /// A number that is never below zero: `take` and `skip` of a
    /// parameter.
    AtLeastZero(Box<Expr>),
    /// A UUID as text, for the functions of strings.
    UuidText(Box<Expr>),
    /// Text as a UUID, NULL when it is none: a string compared with a UUID key
    /// (T181).
    AsUuid(Box<Expr>),
    /// Text that a UUID column is set to, an error when it is none.
    ToUuid(Box<Expr>),
    /// `value in (select ...)`, or `(a, b) in (select ...)`: the rows an
    /// `update` or a `delete` after `sortBy`, `take` or `skip` writes, by
    /// their key (T240, T241). The select's row is a leaf for each of
    /// `values`, in the same order. `whole` when the rows go, or get another
    /// key, so that no other may refer to them meanwhile.
    In {
        values: Vec<Expr>,
        select: Box<Select>,
        whole: bool,
    },
}

impl Expr {
    /// Whether it is a value written in the query, the same for every row.
    pub fn is_literal(&self) -> bool {
        match self {
            Expr::Literal(_) | Expr::Null => true,
            Expr::Unary(_, value) => value.is_literal(),
            _ => false,
        }
    }

    fn each_param(&mut self, f: &mut dyn FnMut(&mut usize)) {
        match self {
            Expr::Param(i, _) => f(i),
            Expr::Column(_)
            | Expr::Joined { .. }
            | Expr::Literal(_)
            | Expr::Null
            | Expr::ValueKeys(_)
            | Expr::CountAll => {}
            Expr::Unary(_, value)
            | Expr::IsNull { value, .. }
            | Expr::AtLeastZero(value)
            | Expr::UuidText(value)
            | Expr::AsUuid(value)
            | Expr::ToUuid(value)
            | Expr::Rank { value, .. } => value.each_param(f),
            Expr::Binary(_, a, b) | Expr::Same { a, b, .. } | Expr::Ordered { a, b, .. } => {
                a.each_param(f);
                b.each_param(f);
            }
            Expr::Func { args, .. } => args.iter_mut().for_each(|a| a.each_param(f)),
            Expr::In { values, select, .. } => {
                values.iter_mut().for_each(|v| v.each_param(f));
                select.each_param(f);
            }
        }
    }
}

impl Select {
    fn each_param(&mut self, f: &mut dyn FnMut(&mut usize)) {
        if let From::Select(inner, _) = &mut self.from {
            inner.each_param(f);
        }
        self.joins.iter_mut().for_each(|j| j.on.each_param(f));
        self.row.each_param(f);
        self.hidden.iter_mut().for_each(|(e, _)| e.each_param(f));
        self.filters.iter_mut().for_each(|e| e.each_param(f));
        self.order.iter_mut().for_each(|o| o.expr.each_param(f));
        for number in [&mut self.limit, &mut self.offset].into_iter().flatten() {
            number.each_param(f);
        }
    }
}

impl Query {
    /// Calls `f` with the index of each parameter its SQL has, as often as
    /// it has it.
    pub fn each_param(&mut self, f: &mut dyn FnMut(&mut usize)) {
        match self {
            Query::Rows(select) | Query::Count(select) | Query::Exists(select) => {
                select.each_param(f)
            }
            Query::Write(write) => {
                match &mut write.action {
                    Action::Insert(columns) => {
                        columns.iter_mut().for_each(|c| c.value.each_param(f))
                    }
                    Action::Update(sets) => sets.iter_mut().for_each(|(_, e)| e.each_param(f)),
                    Action::Delete => {}
                }
                write.filters.iter_mut().for_each(|e| e.each_param(f));
                if let Some(row) = &mut write.returning {
                    row.each_param(f);
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Int(i128),
    Float(f64),
    String(String),
    Bool(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Not,
    Neg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    StartsWith,
    EndsWith,
    Includes,
    Lower,
}

impl Func {
    /// As the program writes it.
    pub fn hex_name(self) -> &'static str {
        match self {
            Func::StartsWith => "String.startsWith",
            Func::EndsWith => "String.endsWith",
            Func::Includes => "String.includes",
            Func::Lower => "String.toLowerCase",
        }
    }
}
