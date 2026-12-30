//! The last look at the traits: as code is made for a function at types
//! that are known to the end.
//!
//! The checker decides once for all the types that a function can be used
//! at, and [`super::Recheck`] asks the same again. Code is made for one of
//! them at a time, and there no variable is left to be mistaken about: a
//! function whose `where` asks for `Hash` gets a type that has it, or the
//! code for it reads something else as a hash.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::traits::Asked;
use super::Recheck;
use crate::resolve::{DefId, Resolution};
use crate::types::{collect_vars, substitute, DeclBody, Scheme, Trait, TyVar, Type};
use crate::Checked;

/// Which traits the types have that a program makes code for.
pub struct Concrete<'a> {
    recheck: Recheck<'a>,
    /// What was found to hold: a type and a built-in trait, or a declared
    /// one with its arguments.
    built_in: HashSet<(Type, Trait)>,
    met: HashSet<(Type, DefId, Vec<Type>)>,
}

impl<'a> Concrete<'a> {
    pub fn new(res: &'a Resolution, checked: &'a Checked) -> Concrete<'a> {
        Concrete {
            recheck: Recheck::new(res, checked),
            built_in: HashSet::new(),
            met: HashSet::new(),
        }
    }

    /// Why `ty` does not have the built-in trait `t`, in words, or `None`
    /// when it has.
    pub fn without(&mut self, ty: &Type, t: Trait) -> Option<String> {
        // An unknown type is in no value: a part that chooses nothing.
        if !known(ty) || self.built_in.contains(&(ty.clone(), t)) {
            return None;
        }
        let has = |r: &Recheck<'_>| r.has(ty, t, &mut Asked::default());
        if let Some(lacking) = self.lacks(has) {
            return Some(self.told(ty, t.name(), &lacking));
        }
        self.built_in.insert((ty.clone(), t));
        None
    }

    /// What `scheme` asks of its variables that the types `map` has for
    /// them do not have, in words.
    pub fn unmet(&mut self, scheme: &Scheme, map: &HashMap<TyVar, Type>) -> Option<String> {
        let open: Vec<TyVar> = (scheme.vars.iter().copied())
            .filter(|v| !map.contains_key(v))
            .collect();
        let built_in = (scheme.bounds.iter())
            .flat_map(|(var, traits)| traits.minimal().map(move |t| (var, t)))
            .filter_map(|(var, t)| Some((map.get(var)?, t)));
        for (ty, t) in built_in {
            if let Some(told) = self.without(ty, t) {
                return Some(told);
            }
        }
        for (var, t, args) in &scheme.declared {
            let Some(ty) = map.get(var).filter(|ty| known(ty)) else {
                continue;
            };
            let args: Vec<Type> = args.iter().map(|a| substitute(a, map)).collect();
            if !args.iter().all(known) {
                continue;
            }
            let question = (ty.clone(), *t, args);
            if self.met.contains(&question) {
                continue;
            }
            let args = &question.2;
            let has = |r: &Recheck<'_>| r.implements(ty, *t, args, &open, &mut Asked::default());
            if let Some(lacking) = self.lacks(has) {
                let name = self.recheck.res.def(*t).name.clone();
                return Some(self.told(ty, &name, &lacking));
            }
            self.met.insert(question);
        }
        None
    }

    /// What `has` says is missing in the eyes of every file: one may see
    /// what an `opaque` alias of its own stands for, and the types may
    /// come from there.
    fn lacks<L>(&mut self, has: impl Fn(&Recheck<'_>) -> Result<(), L>) -> Option<L> {
        self.recheck.file = u32::MAX;
        let lacking = has(&self.recheck).err()?;
        let (res, checked) = (self.recheck.res, self.recheck.checked);
        let files: BTreeSet<u32> = (checked.types.iter())
            .filter(|(_, decl)| decl.opaque && matches!(decl.body, DeclBody::Alias(_)))
            .map(|(id, _)| res.def(*id).file)
            .collect();
        for file in files {
            self.recheck.file = file;
            if has(&self.recheck).is_ok() {
                return None;
            }
        }
        Some(lacking)
    }

    fn told(&self, ty: &Type, name: &str, lacking: &super::Lacking) -> String {
        let shown = self.recheck.show(&[ty, &lacking.ty]);
        if *ty == lacking.ty && name == lacking.name {
            return format!("`{}` has no `{name}`", shown[0]);
        }
        format!(
            "`{}` has no `{name}`: `{}` has no `{}`",
            shown[0], shown[1], lacking.name
        )
    }
}

/// Whether nothing in `ty` is unknown.
fn known(ty: &Type) -> bool {
    let mut vars = Vec::new();
    collect_vars(ty, &mut vars);
    vars.is_empty() && !unknown(ty)
}

fn unknown(ty: &Type) -> bool {
    match ty {
        Type::Error => true,
        Type::Var(_) => false,
        Type::Con(_, args) | Type::Tuple(args) => args.iter().any(unknown),
        Type::Fun(params, ret) => params.iter().any(|p| unknown(&p.ty)) || unknown(ret),
    }
}
