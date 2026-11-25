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

/// The SQL of `query` in `dialect`.
pub fn write(dialect: &dyn Dialect, query: &Query) -> Out {
    let w = Writer { d: dialect };
    match query {
        Query::Rows(select) => w.select(select, false),
        Query::Count(select) => {
            if select.limit.is_some() || select.offset.is_some() {
                let inner = w.select_with(select, vec!["1".to_string()])?;
                Ok(format!(
                    "select count(*) from ({inner}) as {}",
                    dialect.quote("q")
                ))
            } else {
                w.body("count(*)", select, false)
            }
        }
        Query::Exists(select) => {
            let inner = w.select_with(select, vec!["1".to_string()])?;
            Ok(dialect.exists(&inner))
        }
        Query::Write(write) => w.write(write),
    }
}

struct Writer<'d> {
    d: &'d dyn Dialect,
}

impl Writer<'_> {
    /// `select`, with its columns named by their path when `aliased`: a
    /// select inside another.
    fn select(&self, select: &Select, aliased: bool) -> Out {
        let mut columns = Vec::new();
        for (path, expr, kind) in select.row.leaves() {
            let column = self.column(expr, &path, aliased)?;
            // The program reads what the outermost select gives.
            columns.push(if aliased {
                column
            } else {
                self.read(column, kind)
            });
        }
        for (expr, alias) in &select.hidden {
            columns.push(self.column(expr, alias, true)?);
        }
        self.select_with(select, columns)
    }

    fn column(&self, expr: &Expr, name: &str, aliased: bool) -> Out {
        let written = self.expr(expr)?;
        Ok(match expr {
            Expr::Column(c) if !aliased || c == name => written,
            _ if aliased => format!("{written} as {}", self.d.quote(name)),
            _ => written,
        })
    }

    fn select_with(&self, select: &Select, columns: Vec<String>) -> Out {
        self.body(&columns.join(", "), select, true)
    }

    /// `select <columns> from ...`, sorted, limited and offset when
    /// `rows`.
    fn body(&self, columns: &str, select: &Select, rows: bool) -> Out {
        let from = match &select.from {
            From::Table(name) => self.d.quote(name),
            From::Select(inner, name) => {
                format!("({}) as {}", self.select(inner, true)?, self.d.quote(name))
            }
        };
        let mut sql = format!("select {columns} from {from}");
        sql.push_str(&self.filters(&select.filters)?);
        if !rows {
            return Ok(sql);
        }
        if !select.order.is_empty() {
            let mut keys = Vec::new();
            for o in &select.order {
                let mut key = self.expr(&o.expr)?;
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
            sql.push_str(" order by ");
            sql.push_str(&keys.join(", "));
        }
        let limit = select.limit.as_ref().map(|e| self.expr(e)).transpose()?;
        let offset = select.offset.as_ref().map(|e| self.expr(e)).transpose()?;
        let tail = self.d.limit_offset(limit.as_deref(), offset.as_deref());
        if !tail.is_empty() {
            sql.push(' ');
            sql.push_str(&tail);
        }
        Ok(sql)
    }

    /// ` where` and `filters`, all of which must hold, or nothing.
    fn filters(&self, filters: &[Expr]) -> Out {
        if filters.is_empty() {
            return Ok(String::new());
        }
        let mut parts = Vec::new();
        for f in filters {
            parts.push(if filters.len() > 1 {
                self.operand(f)?
            } else {
                self.expr(f)?
            });
        }
        Ok(format!(" where {}", parts.join(" and ")))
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
            | Expr::Param(..)
            | Expr::Null
            | Expr::Rank { .. }
            | Expr::CountAll
            | Expr::AtLeastZero(_)
            | Expr::UuidText(_)
            | Expr::Func {
                func: Func::Lower, ..
            } => written,
            Expr::Literal(Literal::Int(n)) if *n >= 0 => written,
            Expr::Literal(Literal::Float(x)) if *x >= 0.0 => written,
            Expr::Literal(Literal::String(_) | Literal::Bool(_)) => written,
            _ => format!("({written})"),
        })
    }

    fn expr(&self, expr: &Expr) -> Out {
        Ok(match expr {
            Expr::Column(name) => self.d.quote(name),
            Expr::Param(i, base) => self.d.param(i + 1, base),
            Expr::Literal(literal) => self.d.literal(&literal_of(literal)),
            Expr::Null => "null".to_string(),
            Expr::Unary(UnaryOp::Not, value) => format!("not {}", self.operand(value)?),
            Expr::Unary(UnaryOp::Neg, value) => format!("-{}", self.operand(value)?),
            Expr::Binary(op, a, b) => {
                let op = match op {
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
                };
                format!("{} {op} {}", self.operand(a)?, self.operand(b)?)
            }
            Expr::Same { negated, a, b } => {
                self.d.same(&self.operand(a)?, &self.operand(b)?, *negated)
            }
            Expr::IsNull { negated, value } => format!(
                "{} is {}null",
                self.operand(value)?,
                if *negated { "not " } else { "" }
            ),
            Expr::Func { func, args, at } => {
                let mut written = Vec::new();
                let mut literals = Vec::new();
                for arg in args {
                    written.push(self.operand(arg)?);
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
        })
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
