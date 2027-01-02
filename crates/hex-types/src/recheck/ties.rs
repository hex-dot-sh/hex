//! What a call needs and no type says: the row of `Query.insert` is one of
//! its table, the handlers of `Http.contract` have the error of its router,
//! and `Sql.rows`, `Flag.parse` and `Http.client` give a type that a derive
//! was written for.
//!
//! The first checker asks each when it reads the call. This asks again with
//! the types it wrote down, and holds the types a derive made against the
//! record it made them from, field by field.

use hex_syntax::ast::*;
use hex_syntax::Span;

use super::Recheck;
use crate::resolve::DefId;
use crate::types::{DeclBody, FieldType, TyCon, Type};

/// The functions of the stdlib with such a tie: their module and name.
const TIED: [(&str, &str); 6] = [
    ("Query", "insert"),
    ("Http", "contract"),
    ("Http", "handle"),
    ("Http", "client"),
    ("Sql", "rows"),
    ("Flag", "parse"),
];

impl Recheck<'_> {
    /// The function of [`TIED`] that `callee` names.
    pub(super) fn tied(&self, callee: &Expr) -> Option<&'static str> {
        let ExprKind::Var(path) = &callee.kind else {
            return None;
        };
        let id = *self.res.uses.get(&path.last().span)?;
        // A parameter of the stdlib may have such a name.
        self.checked.def_types.get(&id)?;
        let top_level = matches!(
            self.res.def(id).kind,
            crate::DefKind::Value {
                top_level: true,
                ..
            }
        );
        (TIED.iter())
            .find(|(module, name)| top_level && self.is_core(id, module, name))
            .map(|(_, name)| *name)
    }

    /// Checks the call at `span` of the function `name` of [`TIED`], with
    /// its positional arguments and what it gives.
    pub(super) fn tie(&mut self, name: &str, args: &[&Type], ret: &Type, span: Span) {
        // What the call gives, inside its `result` or `router`.
        let ret = self.seen(ret);
        let held = |at: usize| match &ret {
            Type::Con(_, args) => args.get(at).cloned(),
            _ => None,
        };
        let ok = match (name, args) {
            ("insert", [table, row]) => self.inserts(table, row),
            ("contract", [router, handlers]) => {
                let error = match self.seen(router) {
                    Type::Con(_, args) => args.first().cloned(),
                    _ => None,
                };
                error.is_some_and(|error| self.serves(handlers, &error, None))
            }
            ("handle", [handlers, _, route]) => {
                held(1).is_some_and(|error| self.serves(handlers, &error, Some(route)))
            }
            ("client", _) => match &ret {
                Type::Con(TyCon::Named(id), _) => self.checked.clients.contains_key(id),
                _ => false,
            },
            ("rows", _) => match held(0).map(|rows| self.seen(&rows)) {
                Some(Type::Con(TyCon::Array, args)) => self.derived_for(&args[0], |r, id| {
                    let (Some(columns), Some(fields)) = (r.checked.sql.get(&id), r.fields(id))
                    else {
                        return false;
                    };
                    columns.len() == fields.len()
                        && columns.iter().zip(fields).all(|(c, f)| c.name == f.name)
                }),
                _ => false,
            },
            ("parse", _) => held(0).is_some_and(|ty| {
                self.derived_for(&ty, |r, id| {
                    let (Some(flags), Some(fields)) =
                        (r.checked.flag_fields.get(&id), r.fields(id))
                    else {
                        return false;
                    };
                    r.checked.flags.contains(&id)
                        && flags.len() == fields.len()
                        && flags
                            .iter()
                            .zip(fields)
                            .all(|(flag, f)| flag.name == f.name)
                })
            }),
            // A call without all its arguments is refused by the first.
            _ => false,
        };
        if !ok {
            let mut types = args.to_vec();
            types.push(&ret);
            let shown = self.show(&types);
            let message = format!(
                "`{name}` is given `({})` and gives `{}`, which do not belong together",
                shown[..shown.len() - 1].join(", "),
                shown[shown.len() - 1]
            );
            self.report(message, span);
        }
    }

    /// Whether `ty` is a type of which `ok` holds, or one that each use of
    /// the function around chooses: the code generator then refuses a wrong
    /// one.
    fn derived_for(&self, ty: &Type, ok: impl Fn(&Self, DefId) -> bool) -> bool {
        match ty {
            // One that is written says that any type will do.
            Type::Var(_) => !self.names.values().any(|known| known == ty),
            Type::Con(TyCon::Named(id), _) => ok(self, *id),
            _ => false,
        }
    }

    fn fields(&self, id: DefId) -> Option<&[FieldType]> {
        match &self.checked.types.get(&id)?.body {
            DeclBody::Record(fields) => Some(fields),
            _ => None,
        }
    }

    /// Whether `row` is what is inserted into `table`: a record with the
    /// columns of its rows, without only what the database gives.
    fn inserts(&self, table: &Type, row: &Type) -> bool {
        let Type::Con(TyCon::Named(query), args) = table else {
            return false;
        };
        let (Some(Type::Con(TyCon::Named(whole), _)), Type::Con(TyCon::Named(given), _)) =
            (args.first(), row)
        else {
            return false;
        };
        let (Some(columns), Some(fields)) = (self.fields(*whole), self.fields(*given)) else {
            return false;
        };
        let has = |column: &FieldType, names: &[&str]| {
            (column.attributes.iter()).any(|a| names.contains(&a.name.last().text.as_str()))
        };
        // What a column holds when it has a value.
        let held = |ty: &Type| match ty {
            Type::Con(TyCon::Option, args) => args[0].clone(),
            other => other.clone(),
        };
        let known =
            (columns.iter()).all(
                |column| match fields.iter().find(|f| f.name == column.name) {
                    Some(field) => {
                        let may_miss =
                            field.optional || matches!(field.ty, Type::Con(TyCon::Option, _));
                        let filled = column.optional
                            || matches!(column.ty, Type::Con(TyCon::Option, _))
                            || has(column, &["default", "defaultNow", "uuid", "autoIncrement"]);
                        self.same(&held(&field.ty), &held(&column.ty)) && (filled || !may_miss)
                    }
                    None => has(column, &["autoIncrement"]),
                },
            );
        self.is_core(*query, "Query", "query")
            && self.checked.tables.contains_key(whole)
            && known
            && fields
                .iter()
                .all(|f| columns.iter().any(|c| c.name == f.name))
    }

    /// Whether `handlers` are those of a contract whose error is `error`,
    /// and `route` one of its routes.
    fn serves(&self, handlers: &Type, error: &Type, route: Option<&Type>) -> bool {
        let Type::Con(TyCon::Named(id), args) = handlers else {
            return false;
        };
        let Some(contract) = self.checked.contracts.get(id) else {
            return false;
        };
        matches!(args.as_slice(), [found] if self.same(found, error))
            && route.is_none_or(|route| {
                self.same(route, &Type::Con(TyCon::Named(contract.routes), Vec::new()))
            })
    }

    /// Each type that a contract gives has a function for each route, with
    /// the body and the answer that the contract says.
    pub(super) fn contracts(&mut self) {
        let checked = self.checked;
        let handlers = checked.contracts.iter().map(|(id, c)| (*id, c, false));
        let clients = checked.clients.iter().map(|(id, c)| (*id, c, true));
        for (id, contract, client) in handlers.chain(clients) {
            let ok = match (self.fields(contract.table), self.fields(id)) {
                (Some(table), Some(made)) if table.len() == made.len() => {
                    let error = (checked.types.get(&id))
                        .and_then(|decl| decl.params.first().map(|var| Type::Var(*var)));
                    (table.iter().zip(made)).all(|(route, made)| {
                        route.name == made.name
                            && !made.optional
                            && self.route(contract.routes, route, &made.ty, client, error.as_ref())
                    })
                }
                _ => false,
            };
            if !ok {
                self.file = self.res.def(contract.table).file;
                let name = self.res.def(id).name.clone();
                let message = format!("`{name}` has not the functions its contract says");
                self.report(
                    message,
                    self.res.def(contract.table).span.unwrap_or_default(),
                );
            }
        }
    }

    /// Whether `made` is the function that a contract gives for the field
    /// `route`: for a client, or for handlers with the error `error`.
    fn route(
        &self,
        routes: DefId,
        route: &FieldType,
        made: &Type,
        client: bool,
        error: Option<&Type>,
    ) -> bool {
        let Type::Fun(params, ret) = made else {
            return false;
        };
        let mut params = params.iter().map(|p| &p.ty);
        let of_http = |ty: Option<&Type>, name: &str| matches!(ty, Some(Type::Con(TyCon::Named(id), _)) if self.is_core(*id, "Http", name));
        if !client && !of_http(params.next(), "request") {
            return false;
        }
        let Some(DeclBody::Variant(ctors)) = self.checked.types.get(&routes).map(|d| &d.body)
        else {
            return false;
        };
        let same_name = |ctor: &&crate::types::CtorType| {
            let (mut a, mut b) = (ctor.name.chars(), route.name.chars());
            let first = (a.next(), b.next().map(|c| c.to_ascii_uppercase()));
            first.0 == first.1 && a.eq(b)
        };
        let Some(ctor) = ctors.iter().find(same_name) else {
            return false;
        };
        if ctor.payload != crate::CtorPayload::None {
            let taken = Type::Con(TyCon::Named(ctor.id), Vec::new());
            if !params.next().is_some_and(|ty| self.same(ty, &taken)) {
                return false;
            }
        }
        let answer = match &route.ty {
            Type::Fun(body, answer) => {
                let [body] = body.as_slice() else {
                    return false;
                };
                if !params.next().is_some_and(|ty| self.same(ty, &body.ty)) {
                    return false;
                }
                answer
            }
            other => other,
        };
        let Type::Con(TyCon::Result, args) = &**ret else {
            return false;
        };
        params.next().is_none()
            && self.same(&args[0], answer)
            && match error {
                Some(error) => self.same(&args[1], error),
                None => client && of_http(args.get(1), "callError"),
            }
    }
}
