//! The traits that code needs of a type, looked for a second time: `Eq`,
//! `Ord`, `Hash`, `Show` and `Num`, and what the `where` of an `impl` asks.
//!
//! [`crate::types::Subst`] decides them from tables it keeps for each
//! declared type. This goes through the type itself instead, down to the
//! last field, the way the code that compares or shows a value does, and
//! for an `impl` reads what its own operation needs. It shares neither the
//! tables nor the rules with the first.

use std::collections::HashSet;

use hex_syntax::Span;

use super::{option, Map, Recheck};
use crate::check::ImplRecord;
use crate::resolve::{DefId, DeriveDecl};
use crate::types::{
    collect_vars, substitute, CtorPayload, DeclBody, Trait, Traits, TyCon, TyVar, Type,
};

/// The built-in traits a type variable has; `None` where nothing says it,
/// in code that nothing can use.
pub(super) type Has = (TyVar, Option<Traits>);

/// How many types one question goes through: more than the first checker
/// does, which refuses a type that holds more.
const MOST: usize = 100_000;

/// The most parts of a type that is asked about, and how deep they may be
/// nested. A type that holds itself at ever larger types has no end, but no
/// code is made for one larger than this, which is an error of its own:
/// `nest<('a, 'a)>` inside `nest<'a>` is twice as large at each step.
const LARGEST: usize = 10_000;
const DEEPEST: usize = 64;

/// Whether `ty`, or what it is given, is larger than any that code is made
/// for.
pub(super) fn too_large(ty: &Type) -> bool {
    larger(ty, DEEPEST + 1, &mut (LARGEST + 1))
}

/// Whether `ty` has more than `left` parts, which is counted down, or is
/// nested deeper than `deep`.
fn larger(ty: &Type, deep: usize, left: &mut usize) -> bool {
    if deep == 0 || *left == 0 {
        return true;
    }
    *left -= 1;
    let mut larger = |ty: &Type| larger(ty, deep - 1, left);
    match ty {
        Type::Con(_, args) | Type::Tuple(args) => args.iter().any(larger),
        Type::Fun(params, ret) => params.iter().any(|p| larger(&p.ty)) || larger(ret),
        _ => false,
    }
}

/// A trait a type needs and lacks.
pub(super) struct Lacking {
    pub(super) ty: Type,
    pub(super) name: String,
}

/// The questions already asked for one type: a type that holds itself has
/// a trait when everything else in it has.
#[derive(Default)]
pub(super) struct Asked {
    built_in: HashSet<(Type, Trait)>,
    /// And the declared traits, with their arguments: an `impl` with two
    /// operations asks twice for the same of each type inside it.
    pub(super) declared: HashSet<(Type, DefId, Vec<Type>)>,
}

impl Recheck<'_> {
    /// Checks that `ty`, which `what` at `span` works on, has the trait
    /// `t`.
    pub(super) fn needs(&mut self, what: &str, ty: &Type, t: Trait, span: Span) {
        if let Err(lacking) = self.has(ty, t, &mut Asked::default()) {
            self.report_lacking(what, ty, t.name(), &lacking, span);
        }
    }

    pub(super) fn report_lacking(
        &mut self,
        what: &str,
        ty: &Type,
        name: &str,
        lacking: &Lacking,
        span: Span,
    ) {
        let shown = self.show(&[ty, &lacking.ty]);
        let inside = if *ty == lacking.ty && name == lacking.name {
            String::new()
        } else {
            format!(": `{}` has no `{}`", shown[1], lacking.name)
        };
        self.report(
            format!(
                "{what} needs `{}` to have `{name}`, and it does not{inside}",
                shown[0]
            ),
            span,
        );
    }

    /// Whether a value of type `ty` can be compared, hashed, shown or
    /// counted with, as `t` says.
    pub(super) fn has(&self, ty: &Type, t: Trait, asked: &mut Asked) -> Result<(), Lacking> {
        let lacks = || {
            Err(Lacking {
                ty: ty.clone(),
                name: t.name().to_string(),
            })
        };
        match ty {
            Type::Error => lacks(),
            Type::Var(var) => {
                let known = (self.having.iter()).any(|(v, has)| {
                    v == var && has.is_none_or(|has| has.iter().any(|h| implied(h, t)))
                }) || (self.implements.iter()).any(|(v, of, _)| {
                    v == var && self.built_in(*of).is_some_and(|h| implied(h, t))
                });
                if known {
                    Ok(())
                } else {
                    lacks()
                }
            }
            // Shown as `<function>`.
            Type::Fun(..) if t == Trait::Show => Ok(()),
            Type::Fun(..) => lacks(),
            Type::Tuple(_) if matches!(t, Trait::Num | Trait::Integer) => lacks(),
            Type::Tuple(parts) => parts.iter().try_for_each(|part| self.has(part, t, asked)),
            Type::Con(TyCon::Named(id), _) => {
                // The type itself, and what it is given.
                if too_large(ty) {
                    return Ok(());
                }
                if asked.built_in.len() >= MOST {
                    return lacks();
                }
                if !asked.built_in.insert((ty.clone(), t)) {
                    return Ok(());
                }
                self.declared_has(*id, ty, t, asked)
            }
            Type::Con(TyCon::Array | TyCon::Option | TyCon::Result, args) => match t {
                Trait::Num | Trait::Integer => lacks(),
                _ => args.iter().try_for_each(|arg| self.has(arg, t, asked)),
            },
            Type::Con(con, _) => match t {
                Trait::Num if con.is_integer() || con.is_float() => Ok(()),
                Trait::Integer if con.is_integer() => Ok(()),
                Trait::Num | Trait::Integer => lacks(),
                Trait::Eq | Trait::Ord | Trait::Hash | Trait::Show => Ok(()),
            },
        }
    }

    /// [`Recheck::has`] for a type declared with `type`.
    fn declared_has(
        &self,
        id: DefId,
        ty: &Type,
        t: Trait,
        asked: &mut Asked,
    ) -> Result<(), Lacking> {
        let lacks = || {
            Err(Lacking {
                ty: ty.clone(),
                name: t.name().to_string(),
            })
        };
        // In its own file an operator on an `opaque` alias is that of what
        // it stands for, and a function elsewhere runs the `impl`: there
        // both have to do.
        let own = (self.checked.types.get(&id))
            .is_some_and(|decl| decl.opaque && matches!(decl.body, DeclBody::Alias(_)))
            && self.res.def(id).file == self.file;
        if let Some((record, map)) = self.impl_of(ty, |of| self.built_in(of) == Some(t)) {
            let conditions = self.conditions(record, &map, asked);
            if !own || conditions.is_err() {
                return conditions;
            }
        }
        let own_eq = || self.impl_of(ty, |of| self.built_in(of) == Some(Trait::Eq));
        if !own && matches!(t, Trait::Ord | Trait::Hash) && own_eq().is_some() {
            return lacks();
        }
        let Some((decl, map)) = self.declared(ty) else {
            return lacks();
        };
        let mut all = |types: &[&Type]| {
            (types.iter()).try_for_each(|ty| self.has(&substitute(ty, &map), t, asked))
        };
        match (&decl.body, t) {
            (_, Trait::Eq | Trait::Ord | Trait::Hash) if decl.no_eq => lacks(),
            (_, Trait::Show) if decl.no_show => Ok(()),
            // Elsewhere an `opaque` alias is a type of its own, with the
            // traits that every type has.
            (DeclBody::Alias(body), Trait::Num | Trait::Integer) => {
                if decl.opaque && self.res.def(id).file != self.file {
                    lacks()
                } else {
                    all(&[body])
                }
            }
            (_, Trait::Num | Trait::Integer) => lacks(),
            (DeclBody::Alias(body), _) => all(&[body]),
            (DeclBody::Record(fields), _) => all(&fields.iter().map(|f| &f.ty).collect::<Vec<_>>()),
            (DeclBody::Variant(ctors), _) => {
                ctors.iter().try_for_each(|ctor| match &ctor.payload {
                    CtorPayload::None => Ok(()),
                    CtorPayload::Tuple(types) => all(&types.iter().collect::<Vec<_>>()),
                    CtorPayload::Record => {
                        let params = decl.params.iter().map(|v| Type::Var(*v)).collect();
                        all(&[&Type::Con(TyCon::Named(ctor.id), params)])
                    }
                })
            }
        }
    }

    /// The `impl` for `ty` of a trait that `of` accepts, with the types its
    /// variables stand for.
    fn impl_of(&self, ty: &Type, of: impl Fn(DefId) -> bool) -> Option<(&ImplRecord, Map)> {
        // One for `ty` itself goes before one for what an alias stands for.
        let itself = |record: &&ImplRecord| match (&record.for_type, ty) {
            (Type::Con(a, _), Type::Con(b, _)) => a == b,
            _ => false,
        };
        let impls = &self.checked.impls;
        let (first, rest) = (impls.iter().filter(itself), impls.iter());
        first.chain(rest).find_map(|record| {
            if !of(record.trait_def) {
                return None;
            }
            let mut vars = Vec::new();
            collect_vars(&record.for_type, &mut vars);
            let mut map = Map::new();
            (self.fits(&record.for_type, &vars, ty, &mut map)).then_some((record, map))
        })
    }

    /// What the code of the `impl` `record` needs of the types `map` has
    /// for the variables of the type it is for.
    pub(super) fn conditions(
        &self,
        record: &ImplRecord,
        map: &Map,
        asked: &mut Asked,
    ) -> Result<(), Lacking> {
        if record.self_var.is_some() {
            // A derive written in Hex asks its `where` of each parameter of
            // the type, and [`Recheck::derived`] of each field.
            let Some(derive) = self.derive_of(record) else {
                return Ok(());
            };
            return map.values().try_for_each(|ty| {
                (derive.bounds.iter()).try_for_each(|t| self.has_trait(ty, *t, &[], asked))
            });
        }
        let Some(sig) = self.checked.traits.get(&record.trait_def) else {
            return Ok(());
        };
        let mut general: Map = (sig.params.iter().copied())
            .zip(record.args.iter().cloned())
            .collect();
        general.insert(sig.self_var, record.for_type.clone());
        for (member, operation) in &record.members {
            let declared = sig.members.iter().find(|(id, _)| id == member);
            let (Some((_, declared)), Some(scheme)) = (declared, self.scheme(*operation)) else {
                continue;
            };
            // What each variable of the operation is in the `impl`'s head.
            let mut of_head = Map::new();
            let wanted = substitute(declared, &general);
            if !self.fits(&scheme.ty, &scheme.vars, &wanted, &mut of_head) {
                // Reported by [`Recheck::impls`].
                continue;
            }
            let at = |var: &TyVar| {
                let ty = of_head.get(var)?;
                let mut vars = Vec::new();
                collect_vars(ty, &mut vars);
                (vars.iter().all(|v| map.contains_key(v))).then(|| substitute(ty, map))
            };
            for (var, traits) in &scheme.bounds {
                if let Some(ty) = at(var) {
                    (traits.iter()).try_for_each(|t| self.has(&ty, t, asked))?;
                }
            }
            // One that only the trait of a `where` has is any type.
            let open: Vec<TyVar> = (scheme.vars.iter().copied())
                .filter(|v| !of_head.contains_key(v))
                .collect();
            for (var, t, args) in &scheme.declared {
                if let Some(ty) = at(var) {
                    let args: Vec<Type> = (args.iter())
                        .map(|a| substitute(&substitute(a, &of_head), map))
                        .collect();
                    match self.built_in(*t) {
                        Some(t) => self.has(&ty, t, asked)?,
                        None => self.implements(&ty, *t, &args, &open, asked)?,
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether `ty` has the trait `t`, built in or declared.
    fn has_trait(
        &self,
        ty: &Type,
        t: DefId,
        args: &[Type],
        asked: &mut Asked,
    ) -> Result<(), Lacking> {
        match self.built_in(t) {
            Some(t) => self.has(ty, t, asked),
            None => self.implements(ty, t, args, &[], asked),
        }
    }

    /// The derive written in Hex that gives the `impl` `record`.
    fn derive_of(&self, record: &ImplRecord) -> Option<&DeriveDecl> {
        let (_, operation) = record.members.first()?;
        (self.res.user_derives.values())
            .find(|derive| derive.members.iter().any(|(_, id)| id == operation))
    }

    /// Each type that asks for a derive written in Hex holds only what the
    /// `where` of the derive says, where its parameters do.
    pub(super) fn derived(&mut self) {
        let checked = self.checked;
        for record in &checked.impls {
            let Some(derive) = (record.self_var).and_then(|_| self.derive_of(record)) else {
                continue;
            };
            let bounds = derive.bounds.clone();
            let mut vars = Vec::new();
            collect_vars(&record.for_type, &mut vars);
            let asks = (vars.iter())
                .flat_map(|v| bounds.iter().map(|t| (*v, *t, None)))
                .collect();
            let name = self.res.def(record.trait_def).name.clone();
            self.generic(&vars, asks, Vec::new(), |r| {
                for (ty, optional) in r.held(&record.for_type) {
                    let whole = if optional {
                        option(ty.clone())
                    } else {
                        ty.clone()
                    };
                    // The derive may see an optional field whole, or only
                    // what it holds.
                    let inner = match &whole {
                        Type::Con(TyCon::Option, args) => Some(args[0].clone()),
                        _ => None,
                    };
                    for t in &bounds {
                        let Err(lacking) = r.has_trait(&whole, *t, &[], &mut Asked::default())
                        else {
                            continue;
                        };
                        let by_inner = inner.as_ref().is_some_and(|ty| {
                            r.has_trait(ty, *t, &[], &mut Asked::default()).is_ok()
                        });
                        if !by_inner {
                            let needed = r.res.def(*t).name.clone();
                            let what = format!("the derive of `{name}`");
                            r.report_lacking(&what, &ty, &needed, &lacking, record.span);
                        }
                    }
                }
            });
        }
    }

    /// The types that a value of the declared type `ty` holds, and whether
    /// each is in an optional field.
    fn held(&self, ty: &Type) -> Vec<(Type, bool)> {
        let Some((decl, map)) = self.declared(ty) else {
            return Vec::new();
        };
        let fields = |body: &DeclBody| match body {
            DeclBody::Record(fields) => (fields.iter())
                .map(|f| (substitute(&f.ty, &map), f.optional))
                .collect(),
            _ => Vec::new(),
        };
        match &decl.body {
            DeclBody::Variant(ctors) => (ctors.iter())
                .flat_map(|ctor| match &ctor.payload {
                    CtorPayload::None => Vec::new(),
                    CtorPayload::Tuple(types) => (types.iter())
                        .map(|ty| (substitute(ty, &map), false))
                        .collect(),
                    CtorPayload::Record => (self.declared(&Type::Con(
                        TyCon::Named(ctor.id),
                        decl.params.iter().map(|v| map[v].clone()).collect(),
                    )))
                    .map(|(inline, map)| match &inline.body {
                        DeclBody::Record(fields) => (fields.iter())
                            .map(|f| (substitute(&f.ty, &map), f.optional))
                            .collect(),
                        _ => Vec::new(),
                    })
                    .unwrap_or_default(),
                })
                .collect(),
            body => fields(body),
        }
    }

    /// That `ty` lacks the trait `t`.
    pub(super) fn lacking(&self, ty: &Type, t: DefId) -> Lacking {
        Lacking {
            ty: ty.clone(),
            name: self.res.def(t).name.clone(),
        }
    }

    /// Whether nothing says which traits `var` has.
    pub(super) fn unknown(&self, var: TyVar) -> bool {
        self.having.contains(&(var, None))
    }

    /// The built-in trait that `id` is, if it is one.
    pub(super) fn built_in(&self, id: DefId) -> Option<Trait> {
        let def = self.res.def(id);
        let prelude = self.is_stdlib(id)
            && (self.res.file_modules.get(def.file as usize)).is_some_and(|m| m.is_empty());
        if !prelude {
            return None;
        }
        Trait::from_name(&def.name)
    }
}

/// Whether what has the trait `has` has `t` too.
pub(super) fn implied(has: Trait, t: Trait) -> bool {
    has == t || (has == Trait::Ord && t == Trait::Eq) || (has == Trait::Integer && t == Trait::Num)
}
