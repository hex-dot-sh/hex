//! Whether every type that a type with variables can still be has a trait.
//!
//! Most of the time an `impl` is for all of a type, or none is, and
//! [`Subst`] asks what it needs of the type's variables. An `impl` for some
//! of a type, as `impl Show for box<int>` or `impl Hash for pair<'a, 'a>
//! where 'a: Num`, leaves `box<'b>` with a question of another kind: some of
//! the types it can be have the `impl`, the others the structural trait, and
//! code is made for it once for each. This answers it, from what is known of
//! the variables alone: what a `where` says, or what was asked of them.
//!
//! It is a proof and not a search. It binds no variable of [`Subst`] and
//! makes none, and every step must hold: for each `impl` that some of the
//! types have, what it asks for, and for the others what the type is made
//! of. Where it finds no proof, or none soon enough, the answer is no.
//! [`crate::recheck::Concrete`] asks again at the types that code is made
//! for.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::resolve::DefId;
use crate::types::{
    code_fits, collect_vars, con_traits, covers, pair_params, substitute, Scheme, Subst, Trait,
    TyCon, TyVar, Type,
};

/// How many steps a proof may take, how much it may know, and how many
/// times it may tell cases apart, one inside the other ([`Proof::cases`]).
const MOST_STEPS: usize = 10_000;
const MOST_KNOWN: usize = 200;
const MOST_CASES: usize = 4;

/// That a type has a trait.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Fact {
    ty: Type,
    has: Has,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Has {
    BuiltIn(Trait),
    /// One declared in the program, with its type arguments.
    Declared(DefId, Vec<Type>),
}

impl Fact {
    fn at(&self, map: &HashMap<TyVar, Type>) -> Fact {
        let has = match &self.has {
            Has::BuiltIn(t) => Has::BuiltIn(*t),
            Has::Declared(id, args) => {
                Has::Declared(*id, args.iter().map(|a| substitute(a, map)).collect())
            }
        };
        Fact {
            ty: substitute(&self.ty, map),
            has,
        }
    }

    /// Whether what is known to have this has `other` too.
    ///
    /// A type with an `impl Ord` of its own may have no `Eq`. But what is
    /// known to have `Ord` has it from a `where`, which gives it `Eq` too, or
    /// is part of such a type that has both by its structure: one with its
    /// own `Eq` alone has no `Ord`. What is wanted is another matter
    /// ([`asked_by`]).
    fn gives(&self, other: &Fact) -> bool {
        self.ty == other.ty
            && match (&self.has, &other.has) {
                (Has::BuiltIn(a), Has::BuiltIn(b)) => {
                    a == b
                        || matches!(
                            (a, b),
                            (Trait::Ord, Trait::Eq) | (Trait::Integer, Trait::Num)
                        )
                }
                (a, b) => a == b,
            }
    }
}

/// What `scheme`, the head of an `impl`, asks of the types that `map` has
/// for its variables, each trait by itself; `None` when one of them is not in
/// the head.
fn asked_by(scheme: &Scheme, map: &HashMap<TyVar, Type>) -> Option<Vec<Fact>> {
    let mut asked = Vec::new();
    for (var, traits) in &scheme.bounds {
        let ty = map.get(var)?;
        asked.extend(traits.iter().map(|t| Fact {
            ty: ty.clone(),
            has: Has::BuiltIn(t),
        }));
    }
    for (var, id, args) in &scheme.declared {
        let mut vars = Vec::new();
        args.iter().for_each(|arg| collect_vars(arg, &mut vars));
        if vars.iter().any(|var| !map.contains_key(var)) {
            return None;
        }
        asked.push(Fact {
            ty: map.get(var)?.clone(),
            has: Has::Declared(*id, args.iter().map(|a| substitute(a, map)).collect()),
        });
    }
    Some(asked)
}

/// What the variables of `general` stand for in `ty`, when it is `ty` with
/// types in their place.
fn within(general: &Type, ty: &Type) -> Option<HashMap<TyVar, Type>> {
    let mut map = HashMap::new();
    covers(general, ty, &mut map)
        .then(|| (map.into_iter().map(|(var, ty)| (var, ty.clone()))).collect())
}

impl Subst {
    /// Whether each type that `ty` can be has the built-in trait `t`.
    pub(crate) fn holds(&mut self, ty: &Type, t: Trait) -> bool {
        let ty = self.resolve(ty);
        // What is known of the variables, and of those that this names.
        let mut vars = Vec::new();
        collect_vars(&ty, &mut vars);
        let mut facts = Vec::new();
        let mut next = 0;
        while let Some(var) = vars.get(next).copied() {
            next += 1;
            facts.extend(self.traits(var).minimal().map(|t| Fact {
                ty: Type::Var(var),
                has: Has::BuiltIn(t),
            }));
            for (id, args) in self.declared(var).to_vec() {
                let args: Vec<Type> = args.iter().map(|arg| self.resolve(arg)).collect();
                args.iter().for_each(|arg| collect_vars(arg, &mut vars));
                facts.push(Fact {
                    ty: Type::Var(var),
                    has: Has::Declared(id, args),
                });
            }
        }
        let proof = Proof {
            subst: self,
            next: self.made() as u32,
            asked: HashSet::new(),
            to_do: Vec::new(),
        };
        let has = Has::BuiltIn(t);
        proof.find(facts, Fact { ty, has })
    }
}

/// What is known where something is wanted.
#[derive(Clone)]
struct Known {
    facts: Rc<Vec<Fact>>,
    /// The cases that it is in, one inside the other.
    cases: usize,
}

struct Proof<'a> {
    subst: &'a Subst,
    /// The number of the next variable, one of an `impl`'s.
    next: u32,
    /// What was asked, by what was known: a type that holds itself has a
    /// trait when everything else in it has.
    asked: HashSet<(Vec<Fact>, Fact)>,
    /// What is left to prove. Not one inside the other: a type can hold
    /// thousands, one in the next.
    to_do: Vec<(Known, Fact)>,
}

impl Proof<'_> {
    fn find(mut self, known: Vec<Fact>, wanted: Fact) -> bool {
        let known = Known {
            facts: Rc::new(known),
            cases: 0,
        };
        self.to_do.push((known, wanted));
        for _ in 0..MOST_STEPS {
            let Some((known, wanted)) = self.to_do.pop() else {
                return true;
            };
            if !self.step(&known, &wanted) {
                return false;
            }
        }
        false
    }

    /// Whether `wanted` can hold, by what is `known`: what is left of it is
    /// to do.
    fn step(&mut self, known: &Known, wanted: &Fact) -> bool {
        if (known.facts.iter()).any(|fact| fact.gives(wanted)) {
            return true;
        }
        let ty = &wanted.ty;
        if *ty == Type::Error || !self.asked.insert(numbered(&known.facts, wanted)) {
            return true;
        }
        if let Type::Var(var) = ty {
            return self.cases(known, wanted, *var);
        }
        let t = match &wanted.has {
            Has::BuiltIn(t) => *t,
            Has::Declared(id, args) => {
                // The one `impl` for all that this is.
                let asked = (self.subst.impls.iter())
                    .filter(|head| head.trait_def == *id && head.args.len() == args.len())
                    .find_map(|head| {
                        let whole = |ty: &Type, args: &[Type]| {
                            Type::Tuple(std::iter::once(ty).chain(args).cloned().collect())
                        };
                        let map = within(&whole(&head.scheme.ty, &head.args), &whole(ty, args))?;
                        asked_by(&head.scheme, &map)
                    });
                return asked.is_some_and(|asked| self.all(known, asked));
            }
        };
        match ty {
            Type::Var(_) | Type::Error => unreachable!("seen to above"),
            Type::Fun(..) => t == Trait::Show,
            Type::Tuple(parts) => t.structural() && self.each(known, parts, t),
            Type::Con(con @ TyCon::Named(id), args) => self.named(known, (*con, *id), ty, args, t),
            Type::Con(con, args) => con_traits(*con).contains(t) && self.each(known, args, t),
        }
    }

    /// [`Proof::step`] for a variable of which nothing says that it has the
    /// trait. Something may still follow, from a fact about a type that holds
    /// it: `box<'a>` that has `Show` has it by the `impl` for `box<int>`, or
    /// `'a` has it too. So `wanted` holds when it does in each case.
    fn cases(&mut self, known: &Known, wanted: &Fact, var: TyVar) -> bool {
        let subst = self.subst;
        if known.cases == MOST_CASES {
            return false;
        }
        let case = |facts: Vec<Fact>| Known {
            facts: Rc::new(facts),
            cases: known.cases + 1,
        };
        let Some(at) = known.facts.iter().position(|fact| {
            let mut vars = Vec::new();
            collect_vars(&fact.ty, &mut vars);
            // What an `opaque` alias has is not said by its `impl`s alone.
            let alias =
                matches!(&fact.ty, Type::Con(con, _) if subst.transparent.contains_key(con));
            !matches!(fact.ty, Type::Var(_)) && !alias && vars.contains(&var)
        }) else {
            return false;
        };
        let fact = &known.facts[at];
        let heads: Vec<&Scheme> = match &fact.has {
            Has::BuiltIn(t) => (subst.builtin_impls.iter())
                .filter(|(of, _)| of == t)
                .map(|(_, scheme)| scheme)
                .collect(),
            Has::Declared(id, _) => (subst.impls.iter())
                .filter(|head| head.trait_def == *id)
                .map(|head| &head.scheme)
                .collect(),
        };
        for scheme in heads {
            let head = self.apart(scheme);
            let mut meeting = Meeting::new(subst);
            if !meeting.meet(&head.ty, &fact.ty) {
                continue;
            }
            let mut there = Vec::new();
            let any = (known.facts.iter()).all(|fact| self.learn(meeting.fact(fact), &mut there));
            if any {
                self.to_do.push((case(there), meeting.fact(wanted)));
            }
        }
        // By the structural trait: each type in it has it.
        if let (Has::BuiltIn(t), Type::Con(con @ TyCon::Named(id), args)) = (&fact.has, &fact.ty) {
            let lacks = subst.lacks.get(id).copied().unwrap_or_default();
            if con_traits(*con).without(lacks).contains(*t) {
                let mut rest = known.facts.to_vec();
                rest.remove(at);
                let any = args.iter().all(|arg| {
                    let fact = Fact {
                        ty: arg.clone(),
                        has: Has::BuiltIn(*t),
                    };
                    self.learn(fact, &mut rest)
                });
                if any {
                    self.to_do.push((case(rest), wanted.clone()));
                }
            }
        }
        true
    }

    fn all(&mut self, known: &Known, asked: Vec<Fact>) -> bool {
        (self.to_do).extend(asked.into_iter().map(|fact| (known.clone(), fact)));
        true
    }

    fn each(&mut self, known: &Known, types: &[Type], t: Trait) -> bool {
        let has = |ty: &Type| Fact {
            ty: ty.clone(),
            has: Has::BuiltIn(t),
        };
        self.all(known, types.iter().map(has).collect())
    }

    /// [`Proof::step`] for the declared type `ty`, `id` at `args`.
    fn named(
        &mut self,
        known: &Known,
        (con, id): (TyCon, DefId),
        ty: &Type,
        args: &[Type],
        t: Trait,
    ) -> bool {
        // No code is made for a type this large.
        if !code_fits(args) {
            return true;
        }
        let subst = self.subst;
        let heads = || (subst.builtin_impls.iter()).filter(move |(of, _)| *of == t);
        let mut for_all = false;
        for (_, scheme) in heads() {
            if let Some(map) = within(&scheme.ty, ty) {
                let Some(asked) = asked_by(scheme, &map) else {
                    return false;
                };
                for_all = true;
                self.all(known, asked);
                continue;
            }
            // For some of it: what is known of those types, and what the
            // `impl` asks of them.
            let head = self.apart(scheme);
            let mut meeting = Meeting::new(subst);
            if !meeting.meet(&head.ty, ty) {
                continue;
            }
            let mut there = Vec::new();
            let mut any = true;
            for fact in known.facts.iter() {
                any = any && self.learn(meeting.fact(fact), &mut there);
            }
            // None of them has what is known of them.
            if !any {
                continue;
            }
            let map = (head.vars.iter())
                .map(|var| (*var, meeting.resolve(&Type::Var(*var))))
                .collect();
            let Some(asked) = asked_by(&head, &map) else {
                return false;
            };
            let there = Known {
                facts: Rc::new(there),
                cases: known.cases,
            };
            self.all(&there, asked);
        }
        if !for_all && subst.unlike_eq(t, ty) {
            return false;
        }
        // In its own file an operator on an `opaque` alias is that of what
        // it stands for, and a function elsewhere runs the `impl`: both.
        if let Some(body) = subst.stands_for(ty) {
            // `@noEq` on the alias takes away what the type behind it has.
            let removed = matches!(t, Trait::Eq | Trait::Ord | Trait::Hash);
            if removed && !for_all && subst.no_eq_type(ty) {
                return false;
            }
            return self.each(known, &[body], t);
        }
        if for_all {
            return true;
        }
        let lacks = subst.lacks.get(&id).copied().unwrap_or_default();
        if !t.structural()
            || !con_traits(con).without(lacks).contains(t)
            || !self.each(known, args, t)
        {
            return false;
        }
        match subst.conditional.get(&id) {
            Some(held) if !(held.no_show && t == Trait::Show) => {
                let map = (held.params.iter().copied())
                    .zip(args.iter().cloned())
                    .collect();
                let types: Vec<Type> = held.types.iter().map(|t| substitute(t, &map)).collect();
                self.each(known, &types, t)
            }
            _ => true,
        }
    }

    /// `scheme` with variables that no other type has.
    fn apart(&mut self, scheme: &Scheme) -> Scheme {
        let mut vars = scheme.vars.clone();
        collect_vars(&scheme.ty, &mut vars);
        let mut new = HashMap::new();
        for var in vars {
            if let std::collections::hash_map::Entry::Vacant(entry) = new.entry(var) {
                entry.insert(TyVar(self.next));
                self.next += 1;
            }
        }
        let types = new.iter().map(|(a, b)| (*a, Type::Var(*b))).collect();
        let named = |var: &TyVar| new.get(var).copied().unwrap_or(*var);
        Scheme {
            vars: scheme.vars.iter().map(named).collect(),
            bounds: scheme.bounds.iter().map(|(v, t)| (named(v), *t)).collect(),
            declared: (scheme.declared.iter())
                .map(|(var, id, args)| {
                    let args = args.iter().map(|a| substitute(a, &types)).collect();
                    (named(var), *id, args)
                })
                .collect(),
            ty: substitute(&scheme.ty, &types),
        }
    }

    /// Adds `fact` to `known`, or what it comes to; gives `false` when no
    /// type is like that. That a type has a trait says something of what it
    /// is made of only where there is one way for it to have it: `box<'a>`
    /// that has `Show` says nothing yet of `'a` when an `impl` is for
    /// `box<int>` ([`Proof::cases`]).
    fn learn(&self, fact: Fact, known: &mut Vec<Fact>) -> bool {
        let subst = self.subst;
        let ty = &fact.ty;
        let mut each = |types: &[Type], t: Trait| {
            types.iter().all(|ty| {
                let fact = Fact {
                    ty: ty.clone(),
                    has: Has::BuiltIn(t),
                };
                self.learn(fact, known)
            })
        };
        let one = |heads: Vec<&Scheme>| match heads.as_slice() {
            [head] => asked_by(head, &within(&head.ty, ty)?),
            _ => None,
        };
        let comes_to = match (&fact.has, ty) {
            (_, Type::Error) => return true,
            (_, Type::Var(_)) => None,
            (Has::BuiltIn(t), Type::Fun(..)) => return *t == Trait::Show,
            (Has::BuiltIn(t), Type::Tuple(parts)) => return t.structural() && each(parts, *t),
            (Has::BuiltIn(t), Type::Con(con @ TyCon::Named(id), args)) => {
                let heads: Vec<&Scheme> = (subst.builtin_impls.iter())
                    .filter(|(of, scheme)| of == t && Meeting::new(subst).may(&scheme.ty, ty))
                    .map(|(_, scheme)| scheme)
                    .collect();
                if heads.is_empty() && !subst.transparent.contains_key(con) {
                    let lacks = subst.lacks.get(id).copied().unwrap_or_default();
                    if !con_traits(*con).without(lacks).contains(*t) || !each(args, *t) {
                        return false;
                    }
                    if !subst.conditional.contains_key(id) {
                        return true;
                    }
                }
                one(heads).filter(|_| !subst.transparent.contains_key(con))
            }
            (Has::BuiltIn(t), Type::Con(con, args)) => {
                return con_traits(*con).contains(*t) && each(args, *t)
            }
            (Has::Declared(id, _), _) => one((subst.impls.iter())
                .filter(|head| head.trait_def == *id)
                .map(|head| &head.scheme)
                .filter(|scheme| Meeting::new(subst).may(&scheme.ty, ty))
                .collect()),
        };
        match comes_to {
            Some(facts) => facts.into_iter().all(|fact| self.learn(fact, known)),
            None => {
                if known.len() < MOST_KNOWN && !known.contains(&fact) {
                    known.push(fact);
                }
                true
            }
        }
    }
}

/// `known` and `wanted` with their variables numbered as they come, so that
/// the same question about other variables is the same.
fn numbered(known: &[Fact], wanted: &Fact) -> (Vec<Fact>, Fact) {
    let mut vars = Vec::new();
    for fact in std::iter::once(wanted).chain(known) {
        collect_vars(&fact.ty, &mut vars);
        if let Has::Declared(_, args) = &fact.has {
            args.iter().for_each(|arg| collect_vars(arg, &mut vars));
        }
    }
    let map = (vars.iter().enumerate())
        .map(|(i, var)| (*var, Type::Var(TyVar(i as u32))))
        .collect();
    (
        known.iter().map(|fact| fact.at(&map)).collect(),
        wanted.at(&map),
    )
}

/// What the variables of two types stand for where the two are one.
struct Meeting<'a> {
    subst: &'a Subst,
    map: HashMap<TyVar, Type>,
}

impl<'a> Meeting<'a> {
    fn new(subst: &'a Subst) -> Meeting<'a> {
        Meeting {
            subst,
            map: HashMap::new(),
        }
    }

    /// Whether some type is `ty` and one that an `impl` with the head
    /// `head`, whose variables may have the numbers of others, is for.
    fn may(mut self, head: &Type, ty: &Type) -> bool {
        let mut vars = Vec::new();
        collect_vars(head, &mut vars);
        let apart = (vars.iter().enumerate())
            .map(|(i, var)| (*var, Type::Var(TyVar(u32::MAX - i as u32))))
            .collect();
        self.meet(&substitute(head, &apart), ty)
    }

    fn shallow(&self, mut ty: Type) -> Type {
        while let Type::Var(var) = &ty {
            match self.map.get(var) {
                Some(known) => ty = known.clone(),
                None => break,
            }
        }
        ty
    }

    fn resolve(&self, ty: &Type) -> Type {
        match self.shallow(ty.clone()) {
            Type::Con(con, args) => Type::Con(con, args.iter().map(|t| self.resolve(t)).collect()),
            Type::Tuple(parts) => Type::Tuple(parts.iter().map(|t| self.resolve(t)).collect()),
            Type::Fun(params, ret) => Type::Fun(
                params.iter().map(|p| p.map(|t| self.resolve(t))).collect(),
                Box::new(self.resolve(&ret)),
            ),
            other => other,
        }
    }

    fn fact(&self, fact: &Fact) -> Fact {
        let has = match &fact.has {
            Has::BuiltIn(t) => Has::BuiltIn(*t),
            Has::Declared(id, args) => {
                Has::Declared(*id, args.iter().map(|a| self.resolve(a)).collect())
            }
        };
        Fact {
            ty: self.resolve(&fact.ty),
            has,
        }
    }

    fn meet(&mut self, a: &Type, b: &Type) -> bool {
        let (a, b) = (self.shallow(a.clone()), self.shallow(b.clone()));
        match (&a, &b) {
            (Type::Error, _) | (_, Type::Error) => true,
            (Type::Var(x), Type::Var(y)) if x == y => true,
            (Type::Var(var), other) | (other, Type::Var(var)) => {
                // No type holds itself: `'a` is not `box<'a>`.
                let mut vars = Vec::new();
                collect_vars(&self.resolve(other), &mut vars);
                if vars.contains(var) {
                    return false;
                }
                self.map.insert(*var, other.clone());
                true
            }
            (Type::Con(x, xs), Type::Con(y, ys)) if x == y => self.all(xs, ys),
            (Type::Tuple(xs), Type::Tuple(ys)) => self.all(xs, ys),
            (Type::Fun(xs, x), Type::Fun(ys, y)) => {
                pair_params(xs, ys)
                    .is_some_and(|pairs| (pairs.into_iter()).all(|(x, y)| self.meet(x, y)))
                    && self.meet(x, y)
            }
            // Two types that are one where an `opaque` alias is seen
            // through.
            _ => match (self.subst.unfold(&a), self.subst.unfold(&b)) {
                (Some(body), _) => self.meet(&body, &b),
                (None, Some(body)) => self.meet(&a, &body),
                (None, None) => false,
            },
        }
    }

    fn all(&mut self, xs: &[Type], ys: &[Type]) -> bool {
        xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| self.meet(x, y))
    }
}
