//! A query as a tree without a dialect (D140 point 5, T180): what the
//! lambdas of `Query.*` were read into when checking types, and what each
//! dialect writes as SQL when the program is built ([`super::sql`]).

use crate::reflect::lambda::NodeId;

/// A query: its select, and what it gives.
#[derive(Clone, Debug, PartialEq)]
pub enum Query {
    /// The rows of the select.
    Rows(Select),
    /// How many rows the select has: one row, one `int`.
    Count(Select),
    /// Whether the select has a row: one row, one `bool`.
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
}

/// A row: a value of a column type, or a record or a tuple of rows.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Leaf(Expr, Kind),
    Record(Vec<(String, Row)>),
    Tuple(Vec<Row>),
}

impl Row {
    /// Each leaf with its path (`user.name`), in order.
    pub fn leaves(&self) -> Vec<(String, &Expr, &Kind)> {
        let mut out = Vec::new();
        self.collect("", &mut out);
        out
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
        }
    }

    /// The same row with each leaf's expression replaced.
    pub fn map_leaves(&self, f: &mut dyn FnMut(&str, &Expr) -> Expr) -> Row {
        self.map_at("", f)
    }

    fn map_at(&self, path: &str, f: &mut dyn FnMut(&str, &Expr) -> Expr) -> Row {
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
                Row::Leaf(f(name, expr), kind.clone())
            }
            Row::Record(fields) => Row::Record(
                fields
                    .iter()
                    .map(|(name, row)| (name.clone(), row.map_at(&join(name), f)))
                    .collect(),
            ),
            Row::Tuple(items) => Row::Tuple(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, row)| row.map_at(&join(&i.to_string()), f))
                    .collect(),
            ),
        }
    }
}

/// The type of a leaf, as far as SQL cares.
#[derive(Clone, Debug, PartialEq)]
pub struct Kind {
    pub base: Base,
    /// `option`: NULL is `None`.
    pub nullable: bool,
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
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Column(String),
    /// A parameter, by its index among the query's, with the type of its
    /// value, which a dialect may write (Postgres cannot always tell it).
    Param(usize, Base),
    Literal(Literal),
    Null,
    Unary(UnaryOp, Box<Expr>),
    Binary(BinaryOp, Box<Expr>, Box<Expr>),
    /// `==` (or `!=`, when `negated`) where NULL equals NULL, as `None`
    /// equals `None` in Hex.
    Same {
        negated: bool,
        a: Box<Expr>,
        b: Box<Expr>,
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
    /// `count(*)`.
    CountAll,
    /// A number that is never below zero: `take` and `skip` of a
    /// parameter.
    AtLeastZero(Box<Expr>),
    /// A UUID as text, for the functions of strings.
    UuidText(Box<Expr>),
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
