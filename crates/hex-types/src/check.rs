//! Type inference (Hindley-Milner) over a resolved module.
//!
//! Every expression is inferred bottom-up and its type unified with what
//! its context expects. A mismatch is reported at the expression, with a
//! second label at whatever set the expectation: an annotation, the other
//! branch of an `if`, a function's parameter.
//!
//! A `let` whose value is a syntactic value is generalized (D21.8), and
//! type variables in annotations are rigid for the whole top-level binding
//! (D5).
//!
//! Operators require built-in traits of their operands (§3, §8): a type
//! variable remembers them, generalization turns them into `where` bounds,
//! and a variable whose type is never found becomes `unit` when that
//! satisfies them, or an error asking for an annotation (D21.9).
//!
//! Number literals are checked against their type's range (§2), and a
//! mismatch between number types suggests a suffix or `Int.toFloat`.
//!
//! Type declarations (T24) give records, variants with their constructors,
//! and aliases, which are expanded where they are used. A type spread
//! copies the fields of another record type into a new nominal one (D28). `x.name` finds its
//! record type from `x`, or else from the only type with that field; a
//! record literal takes its type from the context (an annotation, a
//! parameter, a spread), or else from the type its fields fit (§7). The
//! context also types the parameters of a function passed as an argument.
//!
//! Patterns are checked against the value they match; a `switch` must
//! handle every case and gets warnings for unreachable ones, and a `let` or
//! parameter pattern must always match (see [`crate::exhaustive`]).
//!
//! Assignment needs a mutable place: a `let mut` variable or `mut`
//! parameter, or a `mut` field or index reached through one (§4, §7).
//!
//! `return` leaves the nearest function and must match its return type;
//! `break` and `continue` need a loop in the same function; the `else` of
//! `let ... else` must never finish (§4). `for` loops over arrays and
//! integer ranges (D20).
//!
//! `try x` gives the `Ok` value of a `result`, or returns its error converted
//! into the function's error type: the same type, or through a constructor
//! of a `@deriving(From)` variant (§11, D16). A `result` thrown away in
//! statement position is an error (D11).
//!
//! A closure may change a `let mut` variable declared outside it only when
//! passed straight to a parameter that runs it on the spot (D10); see
//! [`crate::escape`].
//!
//! The files of the modules a program uses are checked first, each after
//! the files it uses. An `opaque` alias is a type of its own outside its
//! file, and the fields of an `opaque` record are private to it and to
//! the test file of its module (§9, D29, D268).
//!
//! Calls match positional arguments in order and labeled ones by label;
//! `...` and `_` make new functions of the missing arguments (§5, D24,
//! D32).
//!
//! The stdlib's signatures are read like other files (see
//! [`crate::stdlib`]); `try` also converts any error into `Error.t` (D16),
//! and the arguments a stdlib function changes in place must be places
//! that can change (D9). Features of later milestones are reported as not
//! supported yet, and [`check_main`] checks a program's `main` (D33).
//!
//! Stdlib modules without signatures yet (Http, Json, ...) have the type
//! [`Type::Error`], and the values passed to them are poisoned (see
//! [`Subst::poison`]), so they cause no errors until their milestone.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::slice::from_ref;

use hex_syntax::ast::*;
use hex_syntax::fast::FastMap;
use hex_syntax::{Diagnostic, FloatSuffix, IntSuffix, Severity, Span};

mod contract;
mod ctors;
pub mod derives;
mod embed;
mod flags;
mod fuzz;
pub mod lambdas;
mod opens;
mod reflect;
mod schema;
mod sql;
mod trust;
mod wildcard;

pub use contract::{Contract, ContractEntry};
pub use embed::{Embed, EMBED_LIMIT};
use opens::callee_name;
pub use schema::{SchemaDialect, SchemaInfo};
pub use trust::{check_trusting, interface};

use crate::escape;
use crate::exhaustive::{self, Ctor, Domain, Pat};
use crate::literal::{check_float, check_int, float_key, int_domain, int_magnitude};
use crate::recheck::{self, Concrete};
use crate::reflect::is_language_decorator;
use crate::resolve::{
    deriving_paths, is_deriving, is_namespaced, pattern_names, DefId, DefKind, Derive, Place,
    Resolution, PRELUDE_FILE,
};
use crate::suggest::closest;
use crate::types::{
    collect_vars, covers, holds_function, holds_no_eq, overlap, positional, substitute,
    CtorPayload, CtorType, DeclBody, FieldType, Held, ImplHead, Mismatch, Param, Printer, Scheme,
    Subst, Trait, Traits, Transparent, TyCon, TyVar, Type, TypeDecl,
};

/// The `let` level of a top-level binding's value, where the type variables
/// of its annotations live, so that binding generalizes them.
const ITEM_LEVEL: u32 = 1;

/// The traits a `where` clause can name in M1.
const TRAITS: [&str; 5] = ["Eq", "Ord", "Hash", "Show", "Num"];

/// The traits Hex defines (§8), which a program cannot declare again.
pub(crate) const BUILT_IN_TRAITS: [&str; 7] =
    ["Eq", "Ord", "Hash", "Show", "Num", "Iterable", "From"];

/// Whether the type written `ty` mentions `self`.
fn uses_self(ty: &TypeExpr) -> bool {
    match &ty.kind {
        TypeExprKind::Var(_) => false,
        TypeExprKind::Named { path, args } => {
            matches!(path.segments.as_slice(), [name] if name.text == "self")
                || args.iter().any(uses_self)
        }
        TypeExprKind::Tuple(elements) => elements.iter().any(uses_self),
        TypeExprKind::Function { params, ret } => params.iter().any(uses_self) || uses_self(ret),
    }
}

/// What `unit` implements: a leftover variable that needs no more becomes
/// `unit` (D21.9).
const UNIT_TRAITS: [Trait; 4] = [Trait::Eq, Trait::Ord, Trait::Hash, Trait::Show];

#[derive(Debug, Default)]
pub struct Checked {
    /// The type of each binding.
    pub def_types: FastMap<DefId, Scheme>,
    /// The type of each expression, by its span.
    pub expr_types: FastMap<Span, Type>,
    /// The source names of type variables written in annotations, such as
    /// `'a`, for [`Printer::with_names`].
    pub var_names: HashMap<TyVar, String>,
    /// Each type declared with `type`, and the inline record of each
    /// constructor that has one, by id.
    pub types: FastMap<DefId, TypeDecl>,
    /// For each function bound to a name, whether each parameter may keep
    /// a closure passed to it (§5, see [`crate::escape`]).
    pub keeps: FastMap<DefId, Vec<bool>>,
    /// The variables of generic definitions, the only ones left in
    /// `expr_types` and `def_types`; monomorphization replaces them.
    pub generic: HashSet<TyVar>,
    /// Records with `@deriving(Flag)` (D39, T59).
    pub flags: HashSet<DefId>,
    /// Their fields as flags, after their attributes (D126, T140).
    pub flag_fields: HashMap<DefId, Vec<crate::types::FlagField>>,
    /// Types with `@deriving(Json)`, and the inline records of their
    /// constructors, with the JSON key of each field of a record; a
    /// variant has none (T413, D336 (1)). For `Fuzz` and `Flag`, whose
    /// readers name the keys.
    pub json: HashMap<DefId, Vec<crate::types::JsonField>>,
    /// Records with `@deriving(Sql)` and their columns (T132).
    pub sql: HashMap<DefId, Vec<crate::types::SqlField>>,
    /// The functions `@deriving(Sql)` writes, with their type and whether
    /// they write (`toSql`) or read (`fromSql`).
    pub sql_values: HashMap<DefId, (DefId, bool)>,
    /// The closures given to `Shared.modify`, by span: each gives back the
    /// last value of its `mut` parameter with its result (D56).
    pub gives_back: HashSet<Span>,
    /// Each trait declared in the program (T98, T99).
    pub traits: HashMap<DefId, TraitSig>,
    /// Each `impl` of a declared trait, in the order checked (T99), with
    /// those a derive of the reflection layer gives.
    pub impls: Vec<ImplRecord>,
    /// What a derive of the reflection layer computed for a type (D150
    /// tier 2), by the type and the function of the trait's module that
    /// gives it to the program, as `routeTable` (T172).
    pub computed: HashMap<(DefId, String), crate::reflect::Const>,
    /// The tables of `@deriving(Query.Table)` (T179), by their type, for
    /// the `Query` translator and the dialects (D137).
    pub tables: HashMap<DefId, crate::query::Table>,
    /// The contracts of `@deriving(Http.Contract)` (T425), by the type of
    /// their handlers, for the code generator.
    pub contracts: HashMap<DefId, Contract>,
    /// The same contracts by their `client` type (T426).
    pub clients: HashMap<DefId, Contract>,
    /// The types a derive of the reflection layer adds (D150 tier 3), by
    /// the type it ran on and their role: `(user, "insert")` is
    /// `userInsert`.
    pub derived_types: HashMap<(DefId, String), DefId>,
    /// The values a derive of the reflection layer adds, with the type it
    /// ran on and the function of the trait's module whose computed value
    /// they hold: `users` is `(user, "tableOf")`.
    pub derived_values: HashMap<DefId, (DefId, String)>,
    /// The queries read from chains of `Query.*` calls and from tables
    /// (T180, D150 tier 4), without a dialect: the code generator writes
    /// each one's SQL for the dialects the program runs queries on.
    pub queries: Vec<lambdas::QueryInfo>,
    /// The schemas of `Postgres.schema` and `Sqlite.schema` (D140 point 6,
    /// T183), in the order checked, for `hex db`.
    pub schemas: Vec<SchemaInfo>,
    /// The calls of the intrinsics of `Fields` in derive blocks, by span,
    /// which the code generator unrolls for each field (F1).
    pub derive_calls: HashMap<Span, derives::DeriveCall>,
    /// `self.name` in derive blocks, by span, with the block's `self`
    /// (T408).
    pub derive_names: HashMap<Span, TyVar>,
    /// The attributes of derives written in Hex on each type that asks for
    /// one, by the type (T409).
    pub derive_attrs: HashMap<DefId, Vec<derives::AttrRecord>>,
    /// `f.attrs.min`, `c.attrs.x` and `self.attrs.x` in derive blocks, by
    /// span (T409).
    pub derive_attr_reads: HashMap<Span, derives::AttrRead>,
    /// The constructors the checker chose from the expected type, by the
    /// span of the name, where the resolver chose another or none (D331
    /// (2)); [`check`] writes them into `Resolution::uses`.
    pub ctor_uses: FastMap<Span, DefId>,
    /// For completion: the type expected at the probe of
    /// `resolve_program_at`, where the name being typed is, if known; the
    /// constructors offered there are that type's (D331 (2)).
    pub expected_at: Option<Type>,
    /// The calls of `Fs.embedText` and `Fs.embedBytes`, whose files `hex
    /// build` reads into them (D326, D346, T447).
    pub embeds: Vec<Embed>,
    pub notes: Notes,
    pub diagnostics: Vec<Diagnostic>,
}

/// What the types of an expression decided about it, which the code
/// generator could not tell from the types alone. The arguments of an
/// attribute that a type spread copies have types of their own in each type
/// (D28), and so notes of their own ([`derives::AttrRecord::notes`]).
#[derive(Clone, Debug, Default)]
pub struct Notes {
    /// How each `try` turns the error of its value into the one its
    /// function returns, by the span of the `try`: what an `opaque` alias
    /// stands for does not say which conversion was meant.
    pub conversions: HashMap<Span, Conversion>,
    /// The `{}` that are records, by span: where a record whose fields are
    /// all optional is expected, `{}` is that record, every field `None`
    /// (D331 (1), T429). Elsewhere `{}` is an empty block.
    pub empty_records: HashSet<Span>,
    /// What each type variable of a generic `let` that takes its value
    /// apart is where no use of a name decides it, by the span of the
    /// value: the `'a` of `let (none, n) = (None, 1)`. The value is made
    /// again at the types of each use of `none`, and once for `n`.
    pub taken_apart: HashMap<Span, Vec<(TyVar, Type)>>,
    /// The type variables of the other functions of its `let rec ... and`
    /// that a function's own type does not name, so that no use of it
    /// decides them: the `'a` of `walk` for the `count` that calls
    /// `walk([], n)`.
    pub group_vars: HashMap<DefId, Vec<(TyVar, Undecided)>>,
    /// Where a chain of `Query.*` calls is built, by the span of its last
    /// call.
    pub query_uses: HashMap<Span, lambdas::QueryUse>,
}

impl Notes {
    fn extend(&mut self, other: &Notes) {
        let Notes {
            conversions,
            empty_records,
            taken_apart,
            group_vars,
            query_uses,
        } = other.clone();
        self.conversions.extend(conversions);
        self.empty_records.extend(empty_records);
        self.taken_apart.extend(taken_apart);
        self.group_vars.extend(group_vars);
        self.query_uses.extend(query_uses);
    }
}

/// What a type variable is that nothing decides (D21.9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undecided {
    Unit,
    /// It has a trait that `unit` lacks: `a type that implements \`Num\``.
    Needs(String),
}

/// The parts of `value` that the parts of `pattern` take, where both are
/// written as tuples: `(a, b)` and `(x => x, 1)`.
pub fn pairs<'e>(pattern: &'e Pattern, value: &'e Expr) -> Vec<(&'e Pattern, &'e Expr)> {
    match (&pattern.kind, &value.kind) {
        (PatternKind::Tuple(parts), ExprKind::Tuple(values)) if parts.len() == values.len() => {
            (parts.iter().zip(values))
                .flat_map(|(part, value)| pairs(part, value))
                .collect()
        }
        _ => vec![(pattern, value)],
    }
}

/// What `try` does with an error before it returns it (§11, D16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    /// Nothing: the function returns errors of the same type.
    Same,
    /// It becomes an `Error.t` that says what its Show does.
    Show,
    /// The `impl` of `From` at this place of [`Checked::impls`] converts it.
    Impl(usize),
}

/// The operations of a trait (§8): each one's type, with `self` and the
/// trait's parameters as the variables `self_var` and `params`.
#[derive(Clone, Debug)]
pub struct TraitSig {
    pub self_var: TyVar,
    pub params: Vec<TyVar>,
    pub members: Vec<(DefId, Type)>,
}

/// An `impl` of a declared trait (T99): the type it is for, whose
/// variables are its own, and the binding that implements each operation.
#[derive(Clone, Debug)]
pub struct ImplRecord {
    pub trait_def: DefId,
    pub for_type: Type,
    /// The trait's type arguments, as in `impl From<dbError> for ...`.
    pub args: Vec<Type>,
    /// Each operation of the trait, with the `let` of the `impl` for it.
    pub members: Vec<(DefId, DefId)>,
    /// The trait in `impl Trait for type`.
    pub span: Span,
    /// For an `impl` a derive written in Hex gives, the `self` of its
    /// block, which the type it is for replaces (F1).
    pub self_var: Option<TyVar>,
}

/// A value the runtime keeps, which has no Eq, Ord or Hash.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Handle {
    Shared,
    Channel,
}

/// Checks `module` and the files it uses. The constructors the checker
/// chooses from expected types are written into `res.uses`, and the
/// resolver's errors for names they answer are taken back (D331 (2)).
pub fn check(module: &SourceModule, res: &mut Resolution) -> Checked {
    check_passing(module, res, HashSet::new())
}

/// Enough for an expression as deep as the parser takes.
const ESCAPE_STACK: usize = 256 << 20;

/// [`check`], passing over bodies in the files `trusted` (see [`trust`]).
fn check_passing(module: &SourceModule, res: &mut Resolution, trusted: HashSet<u32>) -> Checked {
    let (mut checked, closures) = {
        let res: &Resolution = res;
        std::thread::scope(|scope| {
            // What a closure may do needs no types, so it is found out at
            // the same time.
            let closures = std::thread::Builder::new()
                .name("hex-escape".to_string())
                .stack_size(ESCAPE_STACK)
                .spawn_scoped(scope, || escape::analyze(module, res));
            let checked = check_with(module, res, trusted.clone());
            let closures = match closures.map(|thread| thread.join()) {
                Ok(Ok(closures)) => closures,
                Ok(Err(panic)) => std::panic::resume_unwind(panic),
                Err(_) => escape::analyze(module, res),
            };
            (checked, closures)
        })
    };
    let mut taken_back: Vec<usize> = Vec::new();
    for (span, id) in &checked.ctor_uses {
        res.uses.insert(*span, *id);
        if let Some(index) = res.ctor_unresolved.get(span) {
            taken_back.push(*index);
        }
    }
    // A file without an error had them all answered.
    if !trusted.is_empty() {
        taken_back.extend(trust::answered(res, &trusted));
    }
    taken_back.sort_unstable();
    taken_back.dedup();
    for index in taken_back.into_iter().rev() {
        res.diagnostics.remove(index);
    }
    res.ctor_unresolved.clear();
    checked.keeps = closures.keeps;
    checked.diagnostics.extend(closures.diagnostics);
    if !has_errors(res, &checked) {
        if let Some(span) = unknown_type(&checked) {
            checked.diagnostics.push(recheck::internal_error(
                "the type of this is not known, and nothing said so",
                span,
            ));
        } else if trusted.is_empty() && recheck::enabled() {
            let problems = recheck::recheck(module, res, &checked);
            checked.diagnostics.extend(problems);
        }
    }
    checked
}

/// The first code whose type an error left unknown. Any type fits an
/// unknown one, so no code may be made for it: where no error was
/// reported, the checker forgot one.
fn unknown_type(checked: &Checked) -> Option<Span> {
    fn unknown(ty: &Type) -> bool {
        match ty {
            Type::Error => true,
            Type::Var(_) => false,
            Type::Con(_, args) | Type::Tuple(args) => args.iter().any(unknown),
            Type::Fun(params, ret) => params.iter().any(|p| unknown(&p.ty)) || unknown(ret),
        }
    }
    (checked.expr_types.iter())
        .filter(|(_, ty)| unknown(ty))
        .map(|(span, _)| *span)
        .min_by_key(|span| (span.start, span.end))
}

/// Whether the program has an error, which leaves types unknown.
fn has_errors(res: &Resolution, checked: &Checked) -> bool {
    (res.diagnostics.iter())
        .chain(&checked.diagnostics)
        .any(|d| d.severity == Severity::Error)
}

fn check_with(module: &SourceModule, res: &Resolution, trusted: HashSet<u32>) -> Checked {
    let mut checker = Checker {
        res,
        file: 0,
        trusted,
        subst: Subst::default(),
        out: Checked::default(),
        type_vars: HashMap::new(),
        param_defs: HashMap::new(),
        copied_attribute: false,
        lets: Vec::new(),
        named_vars: Vec::new(),
        generic: HashSet::new(),
        literals: FastMap::default(),
        strings: FastMap::default(),
        empty_blocks: HashSet::new(),
        negated: None,
        fields: HashMap::new(),
        inline_records: HashSet::new(),
        hint: None,
        call_hint: None,
        in_or_alternative: false,
        ctor_of: HashMap::new(),
        record_patterns: HashMap::new(),
        let_names: HashSet::new(),
        param_names: HashSet::new(),
        new_form: None,
        from_types: HashSet::new(),
        flag_calls: Vec::new(),
        client_calls: Vec::new(),
        serving_refs: Vec::new(),
        serving_callees: HashSet::new(),
        flag_refs: Vec::new(),
        flag_callees: HashSet::new(),
        rows_calls: Vec::new(),
        discards: Vec::new(),
        left_open: Vec::new(),
        asked_in: Vec::new(),
        rows_refs: Vec::new(),
        rows_callees: HashSet::new(),
        embed_refs: Vec::new(),
        in_place_refs: Vec::new(),
        in_place_callees: HashSet::new(),
        embed_callees: HashSet::new(),
        open_uses: Vec::new(),
        pending: HashMap::new(),
        visiting: Vec::new(),
        frames: vec![Frame {
            function: None,
            loops: 0,
            part: None,
            test: false,
        }],
        test_function: false,
        in_impl: false,
        impl_states: HashMap::new(),
        declared_types: Vec::new(),
        marked: 0,
        lacks_from: 0,
        lacks_impls: 0,
        conditional_seen: HashSet::new(),
        conditional_impls: 0,
        type_items: HashMap::new(),
        later_types: HashMap::new(),
        early: Vec::new(),
        derived_bodies: false,
        named_early: Vec::new(),
        declared: HashMap::new(),
        near: RefCell::default(),
        open_values: HashMap::new(),
        open_seen: Vec::new(),
        top_let: None,
        wildcard_types: FastMap::default(),
        name_types: FastMap::default(),
        wildcard_switches: Vec::new(),
        derive: None,
        derive_selves: HashMap::new(),
        derive_fields: HashSet::new(),
        impl_vars: Vec::new(),
        attribute_vars: Vec::new(),
        derive_optional: HashMap::new(),
        derive_attr_optional: HashMap::new(),
        derive_requests: Vec::new(),
        derive_scopes: Vec::new(),
        derive_next: None,
        derive_attr_vars: HashMap::new(),
        attr_names: None,
        attr_ctors: HashMap::new(),
        in_place: false,
        index_reads: HashSet::new(),
    };
    checker.prelude();
    // Each file after the files it uses (D14).
    let files = (res.files.iter())
        .map(|loaded| (loaded.id, loaded.module.items.as_slice()))
        .chain([(0, module.items.as_slice())]);
    // Every file's types before any file's values, so what a value's fields
    // say about its type does not depend on the order of files (D411).
    // `opaque` aliases match their representation only in their own file
    // (D29).
    let mut transparent = Vec::new();
    for (id, items) in files.clone() {
        checker.file = id;
        checker.declarations(items);
        transparent.push((id, std::mem::take(&mut checker.subst.transparent)));
    }
    let transparent = checker.with_tested(transparent);
    let traits: Vec<_> = (checker.out.traits.iter())
        .map(|(id, sig)| {
            let operations = sig.members.iter().map(|(_, ty)| ty).collect();
            (*id, sig.self_var, &sig.params[..], operations)
        })
        .collect();
    let tables: Vec<_> = (["Map", "Set"].into_iter())
        .filter_map(|module| checker.core_def(module, crate::resolve::Ns::Type, "t"))
        .collect();
    (checker.subst).mark_keys(&checker.out.types, &traits, &tables);
    checker.named_vars.clear();
    let mut seen_through = HashMap::new();
    for ((id, items), transparent) in files.zip(transparent) {
        checker.file = id;
        checker.subst.transparent = transparent;
        let made = checker.subst.made();
        checker.items(items);
        checker.exposed(items, Visibility::Public);
        checker.left_open(made);
        if !checker.subst.transparent.is_empty() {
            seen_through.insert(id, checker.subst.transparent.clone());
        }
    }
    checker.derive_requests(&seen_through);
    checker.count_arguments();
    checker.kept_outside();
    checker.read_lambdas(module, &seen_through);
    checker.finish(&seen_through)
}

/// A positional argument of a call: a value, or the `_` a new function
/// takes.
enum Slot {
    Given(Span, Type),
    Hole,
}

/// Checks the `main` of a program's main file (§13, D8): `pub`, with type
/// `array<string> => result<unit, 'e>` where `'e: Show`.
pub fn check_main(module: &SourceModule, res: &Resolution, checked: &Checked) -> Vec<Diagnostic> {
    let example = "pub let main = (args: array<string>): result<unit, Error.t> => { ... Ok() }";
    let main = module.items.iter().rev().find_map(|item| match &item.kind {
        ItemKind::Let(Let {
            pattern:
                Pattern {
                    kind: PatternKind::Var(name),
                    ..
                },
            value,
            ..
        }) if name.text == "main" => Some((item, name, value)),
        _ => None,
    });
    let Some((item, name, value)) = main else {
        let start = module.items.first().map_or(0, |i| i.span.start);
        return vec![
            Diagnostic::error("this program has no `main`", Span::empty(start))
                .with_label("the program starts at `main`")
                .with_help(format!("add `{example}`")),
        ];
    };
    let mut out = Vec::new();
    if item.visibility == Visibility::Private {
        out.push(
            Diagnostic::error("`main` must be `pub`", name.span)
                .with_label("not `pub`")
                .with_help("write `pub let main = ...`"),
        );
    }
    let Some(scheme) = res
        .bindings
        .get(&name.span)
        .and_then(|id| checked.def_types.get(id))
    else {
        return out;
    };
    if main_at(scheme).is_none() {
        let type_name = |id: DefId| res.def(id).name.clone();
        let shown = Printer::new(&type_name)
            .with_names(checked.var_names.clone())
            .print(&scheme.ty);
        out.push(
            Diagnostic::error("`main` has the wrong type", name.span)
                .with_label(format!("it has type `{shown}`"))
                .with_help(format!(
                    "`main` takes the program's arguments and returns `result<unit, 'e>`, \
                     where the error can be shown: `{example}`"
                )),
        );
    }
    let error = main_at(scheme).and_then(|at| match &scheme.ty {
        Type::Fun(_, ret) => match substitute(ret, &at) {
            Type::Con(TyCon::Result, args) => args.into_iter().nth(1),
            _ => None,
        },
        _ => None,
    });
    let lacking = error.and_then(|ty| Concrete::new(res, checked).without(&ty, Trait::Show));
    if let Some(lacking) = lacking {
        out.push(
            Diagnostic::error("the error of `main` cannot be shown", name.span)
                .with_label(lacking)
                .with_help(
                    "a program whose `main` returns `Error(e)` writes `${e}` before it ends: write \
                     an `impl Show` for the type, or use another error type, such as `Error.t`",
                ),
        );
    }
    if out.is_empty() && !matches!(value.kind, ExprKind::Function(_)) {
        out.push(
            Diagnostic::error("`main` is not written as a function", value.span)
                .with_label("the program starts here")
                .with_help(format!("write `{example}`")),
        );
    }
    out
}

/// The types the runtime calls `main` at, for each type variable of its
/// scheme: `main` takes an `array<string>` and returns a `result<unit, 'e>`,
/// where any error type will do that implements Show ([`check_main`]). What
/// nothing decides, as the error of a `main` that ends in `Ok()`, is
/// `unit`. `None` when `main` has another type.
pub fn main_at(scheme: &Scheme) -> Option<HashMap<TyVar, Type>> {
    let array = |ty| Type::Con(TyCon::Array, vec![ty]);
    let mut at: HashMap<TyVar, Type> =
        (scheme.vars.iter().map(|var| (*var, Type::unit()))).collect();
    let (params, ret) = match &scheme.ty {
        Type::Fun(params, ret) => (params, ret),
        Type::Error => return Some(at),
        _ => return None,
    };
    let [Param {
        label: None, ty, ..
    }] = params.as_slice()
    else {
        return None;
    };
    match ty {
        Type::Var(var) => {
            at.insert(*var, array(Type::con(TyCon::String)));
        }
        Type::Con(TyCon::Array, of) => match &of[0] {
            Type::Var(var) => {
                at.insert(*var, Type::con(TyCon::String));
            }
            Type::Con(TyCon::String, _) | Type::Error => {}
            _ => return None,
        },
        Type::Error => {}
        _ => return None,
    }
    let unit = |ty: &Type| match ty {
        Type::Var(var) => at.get(var) == Some(&Type::unit()),
        ty => matches!(ty, Type::Error) || *ty == Type::unit(),
    };
    match ret.as_ref() {
        Type::Con(TyCon::Result, of) if unit(&of[0]) => {}
        ret @ Type::Var(var) if unit(ret) => {
            at.insert(*var, Type::Con(TyCon::Result, vec![Type::unit(); 2]));
        }
        Type::Error => {}
        _ => return None,
    }
    runs_at_unit(scheme).then_some(at)
}

/// Whether `scheme` can be used with `unit`, `string` or an array for each of
/// its variables, which have the built-in traits and no other.
fn runs_at_unit(scheme: &Scheme) -> bool {
    let built_in =
        |(_, traits): &(TyVar, Traits)| traits.minimal().all(|t| UNIT_TRAITS.contains(&t));
    scheme.bounds.iter().all(built_in) && scheme.declared.is_empty()
}

/// Where an expected type came from, for the second label of an error.
struct Origin {
    span: Span,
    label: String,
}

impl Origin {
    fn new(span: Span, label: impl Into<String>) -> Option<Origin> {
        Some(Origin {
            span,
            label: label.into(),
        })
    }
}

struct Checker<'a> {
    res: &'a Resolution,
    /// The file being checked, as in [`crate::Def::file`].
    file: u32,
    /// The files whose typed functions are not looked into ([`trust`]).
    trusted: HashSet<u32>,
    subst: Subst,
    out: Checked,
    /// The rigid variable for each `'a` of the current top-level item (D5).
    type_vars: HashMap<DefId, Type>,
    /// The name of each parameter of a declared type.
    param_defs: HashMap<TyVar, DefId>,
    /// Whether what is checked is an attribute that a type spread copies,
    /// where an `'a` is what the spread gives the type it is written on.
    copied_attribute: bool,
    /// The `let`s that the code at hand is in, from the outermost on: where
    /// the (first) value of each is, and the level of its values.
    lets: Vec<(Span, u32)>,
    /// The rigid variables that annotations inside values made, and where.
    named_vars: Vec<(TyVar, Span)>,
    /// Variables that a `let` generalized; they never get a type.
    generic: HashSet<TyVar>,
    /// Number literals by span, for suggesting a suffix in a mismatch.
    literals: FastMap<Span, NumberLiteral>,
    /// String literals by span, for suggesting the typed form of a CSS
    /// selector given as a string (D194).
    strings: FastMap<Span, String>,
    /// Empty blocks `{}` by span, for suggesting how to write a record whose
    /// fields are all optional (D260).
    empty_blocks: HashSet<Span>,
    /// The operand of the `-` being checked, with the span of the whole
    /// `-literal` (D21.11).
    negated: Option<(Span, Span)>,
    /// The record types that declare each field name, to find the type of
    /// `x.name` when `x`'s type is not known yet (§7).
    fields: HashMap<String, Vec<DefId>>,
    /// The inline records of constructors, which a record literal only gets
    /// from its context, as in `Circle({radius: 1.0})`.
    inline_records: HashSet<DefId>,
    /// The type the context expects of the next expression, if known: from
    /// an annotation, a parameter or a field. A record literal uses it to
    /// pick its type (§7); [`Checker::infer`] takes it, so it never reaches
    /// a subexpression by accident.
    hint: Option<Type>,
    /// What a call of a generic constructor is expected to give, for its
    /// arguments' hints (D331 (2)); [`Checker::call`] takes it.
    call_hint: Option<Type>,
    /// Inside the second or later alternative of an or-pattern, whose names
    /// are the first alternative's (the resolver links them).
    in_or_alternative: bool,
    /// The variant type and case index of each declared constructor.
    ctor_of: HashMap<DefId, (DefId, usize)>,
    /// The record type of each record pattern, by span, for exhaustiveness.
    record_patterns: HashMap<Span, DefId>,
    /// Names bound by a `let` and by a parameter, to suggest where to add
    /// `mut` when one is assigned to.
    let_names: HashSet<DefId>,
    param_names: HashSet<DefId>,
    /// While checking the array of `Array.sort` or `Array.reverse`, the
    /// function that returns a new array instead (D92), for the help.
    new_form: Option<&'static str>,
    /// Variants with `@deriving(From)`, which `try` converts errors into
    /// (D16).
    from_types: HashSet<DefId>,
    /// Calls of `Flag.parse`, checked once their record type is known.
    flag_calls: Vec<Span>,
    /// The calls of `Http.client`, whose type is checked at the end, once
    /// the annotation that gives it is known (T426).
    client_calls: Vec<Span>,
    /// Every mention of `Http.contract` and `Http.Contract.handle`, and the
    /// ones called with all their arguments: only a call is tied to the
    /// contract of its handlers.
    serving_refs: Vec<(Span, contract::Serving)>,
    serving_callees: HashSet<Span>,
    /// Every mention of `Flag.parse`, and the ones that are called
    /// directly with all their arguments: only those can be compiled.
    flag_refs: Vec<Span>,
    flag_callees: HashSet<Span>,
    /// Calls of `Sql.rows`, uses of it, and the callees of the calls, as
    /// for `Flag.parse` (T132).
    rows_calls: Vec<Span>,
    rows_refs: Vec<Span>,
    rows_callees: HashSet<Span>,
    /// The values thrown away whose type was not known yet, and their file.
    discards: Vec<(Type, Span, u32)>,
    /// The variables that the files checked so far left open, and what is
    /// asked of them in a file with `opaque` aliases, by that file: another
    /// file may find that one is such an alias ([`Checker::asked_there`]).
    left_open: Vec<TyVar>,
    asked_in: Vec<(TyVar, Traits, u32)>,
    /// Every mention of `Fs.embedText` and `Fs.embedBytes` (with whether
    /// it is `embedBytes`), and the callees of their calls (T447).
    embed_refs: Vec<(Span, bool)>,
    embed_callees: HashSet<Span>,
    /// Every mention of a stdlib function that changes its argument in
    /// place, such as `Array.push`, with its name, and the callees of their
    /// calls: a function value gets no place to change.
    /// With whether it changes an argument in place, or gives back what
    /// its closure changes.
    in_place_refs: Vec<(Span, String, String)>,
    in_place_callees: HashSet<Span>,
    /// The uses of a value from `open` that the file defines itself below
    /// them, each with the code an error about it may be in: the name, or
    /// the call it is the callee of (T449).
    open_uses: Vec<(Span, Span)>,
    /// The records and variants of the `type` item being declared whose
    /// bodies are not read yet; a type spread reads its source first.
    pending: HashMap<DefId, TypeDef>,
    /// The bodies being read, outermost first, each with the spread that
    /// led to it, to report a spread that goes round (D28).
    visiting: Vec<(DefId, Option<Span>)>,
    /// The function being checked, innermost last; the first frame is the
    /// top level, outside any function.
    frames: Vec<Frame>,
    /// Set for the next function checked: a test without an annotation
    /// (D42).
    test_function: bool,
    /// Set while the operations of an `impl` are checked, whose bounds go
    /// on the `impl` (T99).
    in_impl: bool,
    /// The `impl`s whose head is checked and operations are not yet.
    impl_states: HashMap<Span, ImplState>,
    /// The types in `out.types`, as they were added and again when given
    /// a body: those
    /// before `marked` are in `subst.incomparable` and `subst.no_eq` if
    /// they belong there, and [`Checker::mark_lacks`] has decided those
    /// before `lacks_from`, with `lacks_impls` `impl`s of Eq, Ord and Hash
    /// known. So one more type does not mean going through all of them.
    declared_types: Vec<DefId>,
    marked: usize,
    lacks_from: usize,
    lacks_impls: usize,
    /// The types [`Checker::mark_conditional`] has decided, and with how
    /// many `impl`s of built-in traits.
    conditional_seen: HashSet<DefId>,
    conditional_impls: usize,
    /// The type items checked so far, with their decorators, by each of
    /// their types: what `@Query.Table.references(user)` reads of `user`.
    type_items: HashMap<DefId, (TypeDef, Vec<Decorator>)>,
    /// The type items of the lists of items being checked, by each of
    /// their types, so `@Query.Table.references(team)` reads a table
    /// declared below it in the same file, declaring it early (D186).
    later_types: HashMap<DefId, Rc<(TypeItem, Vec<Decorator>)>>,
    /// The types declared early, in the order they were, until what reads
    /// them has ([`Checker::undeclare`]).
    early: Vec<DefId>,
    /// Set when a derive gave a type its body, after the item was marked.
    derived_bodies: bool,
    /// Each type named before it is declared, as a trait names what a derive
    /// below makes: how many arguments it was given, where, and in which
    /// file ([`Checker::count_arguments`]).
    named_early: Vec<(DefId, usize, Span, u32)>,
    /// What [`Checker::declarations`] reported, by the item it is about,
    /// for [`Checker::items`] to report in the order of the code.
    declared: HashMap<Declared, Vec<Diagnostic>>,
    /// The files around the current one, once a field asks for them.
    near: RefCell<Near>,
    /// The values at the top of a file whose type their uses decide, such
    /// as `Shared.make([])`, and those the current item uses.
    open_values: HashMap<DefId, OpenValue>,
    open_seen: Vec<DefId>,
    /// The value of the `let` at the top of a module being checked, where a
    /// schema may be written (D140 point 6).
    top_let: Option<Span>,
    /// The type each `_` of a pattern matches, for `@noWildcard`.
    wildcard_types: FastMap<Span, Type>,
    /// The type each name a pattern binds matches, for `@noWildcard`.
    name_types: FastMap<Span, Type>,
    /// The `switch`es with a `_`, checked for `@noWildcard` once every
    /// type is known (D267 (v)).
    wildcard_switches: Vec<wildcard::WildcardSwitch>,
    /// The derive block being checked (F1).
    derive: Option<derives::DeriveState>,
    /// The `self` of each derive block, by the definition of its `self`,
    /// shared by the block and the `impl`s it gives.
    derive_selves: HashMap<DefId, TyVar>,
    /// The `'field` of each function given to an intrinsic, which no `let`
    /// generalizes.
    derive_fields: HashSet<TyVar>,
    /// The type variables of the `impl` whose operations are checked now.
    impl_vars: Vec<TyVar>,
    /// The `'a` of the type whose attributes are checked.
    attribute_vars: Vec<TyVar>,
    /// For each derive block, by its trait's span: whether some intrinsic
    /// takes optional fields whole, and whether some takes them through
    /// `~optional`.
    derive_optional: HashMap<Span, (bool, bool)>,
    /// For each attribute that its own derive reads of a field: whether
    /// anywhere of an optional one.
    derive_attr_optional: HashMap<DefId, bool>,
    /// The types that ask for a derive written in Hex, whose fields are
    /// checked against its `where` once every block is checked.
    derive_requests: Vec<derives::DeriveRequest>,
    /// In a derive block, one entry per function being checked: what it
    /// is given to, or `None` for an ordinary function, which the code
    /// generator does not unroll (T408).
    derive_scopes: Vec<Option<derives::Unroll>>,
    /// What the next function checked is given to.
    derive_next: Option<derives::Unroll>,
    /// The `'field` of each attribute of a derive written in Hex, by its
    /// definition: what a use of the attribute makes the field's type.
    derive_attr_vars: HashMap<DefId, TyVar>,
    /// While the arguments of an attribute are checked, the names bound in
    /// them, for [`derives::AttrRecord::names`].
    attr_names: Option<Vec<DefId>>,
    /// The constructor each bare name in those arguments was read as.
    attr_ctors: HashMap<Span, DefId>,
    /// While the target of an assignment, or an `@inout` argument, is
    /// checked: `xs[i]` there is the element, which that code changes
    /// (D343). A read is an `option`.
    in_place: bool,
    /// Reads `xs[i]`, whose type is `option`, for the mismatch help (D343).
    index_reads: HashSet<Span>,
}

/// The errors of a list of items that [`Checker::declarations`] found.
#[derive(PartialEq, Eq, Hash)]
enum Declared {
    /// In its traits and the heads of its `impl`s and derives, by the span
    /// of the list's first item.
    Heads(Span),
    /// In the `type` item at this span, and its derives.
    Type(Span),
}

/// A value whose type its own code leaves open: the first use that needs a
/// type gives it one, wherever that use is (D411).
struct OpenValue {
    /// The variables its type still had after its own item.
    vars: Vec<TyVar>,
    /// Its last use while one of them was open. Once none is, that use is
    /// the one that decided.
    decided: Option<Span>,
}

/// The files that `file` uses and those that use it, through others too.
#[derive(Default)]
struct Near {
    file: Option<u32>,
    uses: HashSet<u32>,
    used_by: HashSet<u32>,
}

/// How far a type is from the current file: of the types a field may
/// choose, the nearest one is chosen (§7, D411).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Distance {
    /// In this file, or in the module this file tests.
    Own,
    /// In a file this one uses, directly or through others.
    Used,
    /// In another file of the program.
    Other,
}

/// What [`Checker::impl_head`] leaves for [`Checker::impl_item`].
struct ImplState {
    trait_name: String,
    sig: TraitSig,
    /// The trait's variables, `self` and its parameters, to their types.
    map: HashMap<TyVar, Type>,
    for_ty: Type,
    /// The `impl`'s own `'a`s.
    type_vars: HashMap<DefId, Type>,
    /// Its place in [`Checked::impls`].
    index: usize,
}

/// What `return`, `break` and `continue` refer to at some point.
struct Frame {
    /// The return type of the enclosing function, and what set it: its
    /// annotation or its first `return`.
    function: Option<(Type, Option<(Span, &'static str)>)>,
    /// How many loops of this function enclose the code.
    loops: usize,
    /// What the code is a part of, when that is not a body: there
    /// `return`, `try`, `break` or `continue` has nothing to leave.
    part: Option<Part>,
    /// Whether the function is a test without an annotation, whose error
    /// type is `Error.t` when nothing else fixes it (D42).
    test: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// The default of a parameter. It runs in the function that has the
    /// parameter, whose return type is not known to it, and not where the
    /// function is written.
    Default,
    /// The condition of a `while`.
    Condition,
}

/// A number literal as written: sign and digits, without the suffix.
struct NumberLiteral {
    text: String,
    float: bool,
}

impl Checker<'_> {
    /// Types of the prelude's values and constructors.
    fn prelude(&mut self) {
        let a = self.subst.fresh();
        let e = self.subst.fresh();
        let Type::Var(va) = a else { unreachable!() };
        let Type::Var(ve) = e else { unreachable!() };
        let option = Type::Con(TyCon::Option, vec![a.clone()]);
        let result = Type::Con(TyCon::Result, vec![a.clone(), e.clone()]);
        let fun = |param: &Type, ret: &Type| {
            Type::Fun(
                vec![Param::positional(param.clone())],
                Box::new(ret.clone()),
            )
        };
        let prelude = [
            ("Some", vec![va], fun(&a, &option)),
            ("None", vec![va], option.clone()),
            ("Ok", vec![va, ve], fun(&a, &result)),
            ("Error", vec![va, ve], fun(&e, &result)),
            ("panic", vec![va], fun(&Type::con(TyCon::String), &a)),
        ];
        for (name, vars, ty) in prelude {
            let id = self.prelude_def(name);
            self.generic.extend(&vars);
            let bounds = Vec::new();
            let declared = Vec::new();
            self.out.def_types.insert(
                id,
                Scheme {
                    vars,
                    bounds,
                    declared,
                    ty,
                },
            );
        }
    }

    fn prelude_def(&self, name: &str) -> DefId {
        let index = self
            .res
            .defs
            .iter()
            .position(|def| def.span.is_none() && def.name == name)
            .expect("the resolver defines the prelude");
        DefId(index as u32)
    }

    fn finish(mut self, aliases: &HashMap<u32, Transparent>) -> Checked {
        self.check_wildcards();
        self.check_flag_calls();
        self.check_client_calls();
        self.check_serving_refs();
        self.check_rows_calls();
        let here = (self.file, self.subst.transparent.clone());
        for (ty, span, file) in std::mem::take(&mut self.discards) {
            self.file = file;
            self.subst.transparent = aliases.get(&file).cloned().unwrap_or_default();
            self.discarded(&ty, span);
        }
        self.asked_there(aliases);
        (self.file, self.subst.transparent) = here;
        self.check_embed_refs();
        self.check_in_place_refs();
        self.explain_opens();
        self.default_leftovers();
        if let Some(ty) = self.out.expected_at.take() {
            self.out.expected_at = Some(self.subst.resolve(&ty));
        }
        let types: Vec<(Span, Type)> = self.out.expr_types.drain().collect();
        for (span, ty) in types {
            let ty = self.subst.resolve(&ty);
            self.out.expr_types.insert(span, ty);
        }
        let defs: Vec<(DefId, Scheme)> = self.out.def_types.drain().collect();
        for (id, mut scheme) in defs {
            self.subst.resolve_scheme(&mut scheme);
            self.out.def_types.insert(id, scheme);
        }
        for record in self.out.derive_attrs.values_mut().flatten() {
            record.ty = self.subst.resolve(&record.ty);
            if let Some((_, ty)) = &mut record.field {
                *ty = self.subst.resolve(ty);
            }
            for ty in record.types.values_mut() {
                *ty = self.subst.resolve(ty);
            }
            for scheme in record.names.values_mut() {
                self.subst.resolve_scheme(scheme);
            }
        }
        self.out.var_names = self.subst.rigid_names().collect();
        self.out.generic = std::mem::take(&mut self.generic);
        self.out
    }

    /// Notes the variables that the current file leaves open: those it made
    /// since there were `made`, and those open before it that still are.
    fn left_open(&mut self, made: usize) {
        let mut open = std::mem::take(&mut self.left_open);
        open.retain(|var| self.subst.is_open(*var));
        let own = self.subst.unbound_since(made);
        open.extend(own.into_iter().filter(|var| !self.generic.contains(var)));
        if !self.subst.transparent.is_empty() {
            for var in &open {
                let traits = self.subst.traits(*var);
                if !traits.is_empty() {
                    self.asked_in.push((*var, traits, self.file));
                }
            }
        }
        self.left_open = open;
    }

    /// Asks the types that a file left open, and another file found, for what
    /// they are used as, as the first file sees them. In the file of an
    /// `opaque` alias an operator on it is the one of what it stands for,
    /// which the file that found the type cannot know.
    fn asked_there(&mut self, aliases: &HashMap<u32, Transparent>) {
        for (var, traits, file) in std::mem::take(&mut self.asked_in) {
            self.file = file;
            self.subst.transparent = aliases.get(&file).cloned().unwrap_or_default();
            let ty = Type::Var(var);
            let Some(span) = self.subst.origin(var) else {
                continue;
            };
            let Err(mismatch) = self.subst.require(&ty, traits, span) else {
                continue;
            };
            let [shown] = self.show(&[&ty]).try_into().expect("one");
            let lacks = match mismatch {
                Mismatch::Trait { ty, missing } => self.lacks(&ty, missing),
                _ => format!("`{shown}` has not all that is asked of it here"),
            };
            self.report(
                Diagnostic::error(lacks, span)
                    .with_label(format!("this is a `{shown}`, as another file says"))
                    .with_help(format!(
                        "in the file of an `opaque` type an operator on it is the one of the type \
                         it names; move this function to another file, or write the type here, \
                         as in `(v: {shown})`, to see what is missing"
                    )),
            );
            self.subst.poison(&ty);
        }
    }

    /// Counts the arguments of each type that was named before it was
    /// declared, as [`Checker::type_expr`] does for the others: a trait may
    /// name a type that a derive makes, which is known only below it.
    fn count_arguments(&mut self) {
        for (id, given, span, file) in std::mem::take(&mut self.named_early) {
            let Some(decl) = self.out.types.get(&id) else {
                continue;
            };
            let (name, arity) = (decl.name.clone(), decl.params.len());
            // What was read again below was counted there.
            let told = |d: &Diagnostic| d.primary.span == span;
            if given == arity || self.out.diagnostics.iter().any(told) {
                continue;
            }
            self.file = file;
            self.wrong_arity(&name, arity, given, span);
        }
    }

    /// A top-level value is made once, so its type holds no `'a` that an
    /// `impl`, a derive or a function declares: it would keep a value of one
    /// type for the uses at every other. A function finds that itself where
    /// it is used, as its `'a` is then not generic; the types of an `impl`
    /// and a derive are those of the trait.
    fn kept_outside(&mut self) {
        if self.errors() > 0 {
            // That may be why.
            return;
        }
        let values: Vec<(DefId, Scheme)> = (self.out.def_types.iter())
            .filter(|(id, _)| {
                matches!(
                    self.res.def(**id).kind,
                    DefKind::Value {
                        top_level: true,
                        ..
                    }
                )
            })
            .map(|(id, scheme)| (*id, scheme.clone()))
            .collect();
        let mut found: Vec<(Span, DefId, Type, TyVar)> = Vec::new();
        for (id, scheme) in values {
            let ty = self.subst.resolve(&scheme.ty);
            let mut vars = Vec::new();
            collect_vars(&ty, &mut vars);
            vars.retain(|var| !scheme.vars.contains(var) && self.subst.is_rigid(*var));
            if let (Some(&var), Some(span)) = (vars.first(), self.res.def(id).span) {
                found.push((span, id, ty, var));
            }
        }
        // Once for each `'a`: at the value that keeps it, before the functions
        // that have it.
        found.sort_by_key(|(span, _, ty, _)| (matches!(ty, Type::Fun(..)), span.start));
        let mut told = HashSet::new();
        for (span, id, ty, var) in found.clone() {
            if !told.insert(var) {
                continue;
            }
            self.file = self.res.file_at(span);
            let name = self.res.def(id).name.clone();
            let [kept, own] = (self.show(&[&ty, &Type::Var(var)]).try_into()).expect("two");
            // The first place that has one, or a function whose type has it,
            // for the error to show both.
            let types: Vec<(Span, Type)> = (self.out.expr_types.iter())
                .map(|(at, ty)| (*at, ty.clone()))
                .collect();
            let from = (types.into_iter())
                .filter(|(_, ty)| self.subst.shallow(ty) == Type::Var(var))
                .map(|(at, _)| at)
                .min_by_key(|at| (at.start, at.end))
                .map(|at| (at, format!("this is a `{own}`")))
                .or_else(|| {
                    let (at, ..) = (found.iter()).find(|(at, _, _, v)| *v == var && *at != span)?;
                    Some((*at, format!("here `{own}` is any type")))
                });
            let mut diagnostic = Diagnostic::error(
                format!("`{name}` cannot keep a value of the type `{own}`"),
                span,
            )
            .with_label(format!(
                "its type is `{kept}`, but `{own}` is another type at each use"
            ))
            .with_help(format!(
                "a top-level value has one type: write it, as in `let {name}: ...`, and give it \
                 values of that type"
            ));
            if let Some((at, label)) = from {
                diagnostic = diagnostic.with_secondary(at, label);
            }
            self.report(diagnostic);
        }
    }

    /// Gives a type to every variable inference left open (D21.9): `unit`
    /// when it satisfies the variable's traits, otherwise an error. So too
    /// each `'b` that an annotation in a function names and the function's
    /// type does not: no caller can choose it.
    fn default_leftovers(&mut self) {
        let mut reported = HashSet::new();
        let named: HashMap<TyVar, Span> =
            std::mem::take(&mut self.named_vars).into_iter().collect();
        let mut left = self.subst.unbound();
        left.extend(named.keys().copied());
        left.sort_unstable();
        for var in left {
            if self.generic.contains(&var) {
                continue;
            }
            let Some(needs) = self.lacks_default(var) else {
                self.subst.settle(var, Type::unit());
                continue;
            };
            self.subst.settle(var, Type::Error);
            let Some(span) = self.subst.origin(var).or(named.get(&var).copied()) else {
                continue;
            };
            if !reported.insert(span) {
                continue;
            }
            self.report(
                Diagnostic::error("cannot tell which type this is", span)
                    .with_label(format!("this needs {needs}, but nothing says which"))
                    .with_help("add a type annotation, such as `(a: int)` or `let x: float = ...`"),
            );
        }
    }

    // Errors.

    fn report(&mut self, diagnostic: Diagnostic) {
        self.out.diagnostics.push(diagnostic);
    }

    /// How many errors were reported; a warning says nothing against the
    /// types of a program.
    fn errors(&self) -> usize {
        (self.out.diagnostics.iter())
            .filter(|d| d.severity == Severity::Error)
            .count()
    }

    /// Prints types for a message, naming variables consistently.
    fn show(&mut self, types: &[&Type]) -> Vec<String> {
        let resolved: Vec<Type> = types.iter().map(|t| self.subst.resolve(t)).collect();
        let (res, file) = (self.res, self.file);
        // A type from another file is shown with its module: `Store.t`.
        let type_name = |id: DefId| res.type_path(id, file);
        let mut printer = Printer::new(&type_name).with_names(self.subst.rigid_names());
        printer.print_all(&resolved)
    }

    /// Unifies `found`, the type of the code at `span`, with `expected`, and
    /// reports a mismatch. Returns whether they matched.
    fn expect(
        &mut self,
        found: &Type,
        span: Span,
        expected: &Type,
        origin: Option<Origin>,
    ) -> bool {
        match self.subst.unify(expected, found) {
            Ok(()) => true,
            Err(mismatch @ (Mismatch::Types | Mismatch::Rigid { .. })) => {
                let help = match mismatch {
                    Mismatch::Rigid { var, other } => Some(self.rigid_help(var, &other)),
                    _ => self
                        .key_help(from_ref(expected), from_ref(found))
                        .or_else(|| self.number_help(span, expected, found))
                        .or_else(|| self.optional_help(expected, found))
                        .or_else(|| self.index_help(span, found))
                        .or_else(|| self.schema_help(expected, found))
                        .or_else(|| self.selector_help(span, expected, found))
                        .or_else(|| self.empty_record_help(span, expected))
                        .or_else(|| self.unit_param_help(expected, found)),
                };
                let decided = self.decided_elsewhere(span, &[expected, found]);
                let [expected, found] = self.show(&[expected, found]).try_into().expect("two");
                let mut diagnostic = Diagnostic::error("mismatched types", span)
                    .with_label(format!("expected `{expected}`, found `{found}`"));
                if let Some(origin) = origin {
                    diagnostic = diagnostic.with_secondary(origin.span, origin.label);
                }
                if let Some((span, label)) = decided {
                    diagnostic = diagnostic.with_secondary(span, label);
                }
                if let Some(help) = help {
                    diagnostic = diagnostic.with_help(help);
                }
                self.report(diagnostic);
                false
            }
            Err(Mismatch::Trait { ty, missing }) => {
                let message = self.lacks(&ty, missing);
                let [name, found] = self.show(&[&ty, found]).try_into().expect("two");
                let wants = match missing {
                    Trait::Integer => "an integer type".to_string(),
                    t => format!("a type that implements `{}`", t.name()),
                };
                // A part of the value's type lacks it, as the elements do
                // for `compare` given to `Array.toSorted`.
                let label = match missing {
                    _ if name == found => format!("expected {wants}, found `{found}`"),
                    Trait::Integer => format!("this needs `{name}` to be an integer type"),
                    t => format!("this needs `{name}` to implement `{}`", t.name()),
                };
                let mut diagnostic = Diagnostic::error(message, span).with_label(label);
                if let Some(origin) = origin {
                    diagnostic = diagnostic.with_secondary(origin.span, origin.label);
                }
                let help = self.trait_help(&ty, missing, None);
                self.report(diagnostic.with_help(help));
                false
            }
            Err(Mismatch::Declared { ty, missing }) => {
                let [name, found] = self.show(&[&ty, found]).try_into().expect("two");
                // A trait a built-in derive implements is named as
                // `@deriving` names it: `Http.Route` (D151). One with a
                // derive written in Hex is named by its path, as
                // `Symmetry.Rename`, and the help names its derive as
                // `@deriving` does, `Symmetry` (`derive_name`).
                let derive = self.res.derive_of(missing);
                let (trait_name, deriving) = match derive {
                    Some(Derive::User(_)) => (
                        self.res.type_path(missing, self.file),
                        self.res.derive_name(missing, self.file),
                    ),
                    Some(derive) => (derive.name().to_string(), derive.name().to_string()),
                    None => (
                        self.res.trait_label(missing),
                        self.res.deriving_label(missing),
                    ),
                };
                let rigid = self.is_rigid(&ty);
                let message = if rigid {
                    format!("`{name}` might not implement `{trait_name}`")
                } else {
                    format!("`{name}` does not implement `{trait_name}`")
                };
                let label = if name == found {
                    format!("expected a type that implements `{trait_name}`, found `{found}`")
                } else {
                    format!("this needs `{name}` to implement `{trait_name}`")
                };
                let mut diagnostic = Diagnostic::error(message, span).with_label(label);
                if let Some(origin) = origin {
                    diagnostic = diagnostic.with_secondary(origin.span, origin.label);
                }
                let help = if rigid {
                    self.where_help(&name, &trait_name)
                } else if derive.is_some()
                    && matches!(self.subst.shallow(&ty), Type::Con(TyCon::Named(_), _))
                    && self.own_type(&ty)
                {
                    // Nothing derives it for the type unasked (D152).
                    format!("add `@deriving({deriving})` above `type {name}`")
                } else if derive.is_some() && matches!(self.subst.shallow(&ty), Type::Fun(..)) {
                    // A constructor named without its payload (T210).
                    format!(
                        "a function never implements `{trait_name}`; if this is a constructor, \
                         give it its payload: `Name(...)`"
                    )
                } else if self.res.stdlib_files.contains(&self.res.def(missing).file)
                    && matches!(self.subst.shallow(&ty), Type::Con(TyCon::Named(_), _))
                    && !self.own_type(&ty)
                {
                    // `Map.t<int, note>` for `Json.Codec` (T444): no derive
                    // or `impl` can be written for it.
                    format!(
                        "`{trait_name}` and `{name}` are both of the standard library, so no \
                         `impl` can be written here; use a type that has `{trait_name}`"
                    )
                } else if derive.is_some() {
                    // A derive's trait is for a type of one's own (T210).
                    format!(
                        "`@deriving({deriving})` goes above a type of your own; give a value \
                         of one"
                    )
                } else if self.res.stdlib_files.contains(&self.res.def(missing).file)
                    && !self.own_type(&ty)
                {
                    // Coherence: an `impl` lives in the module of the trait
                    // or of the type, and neither is of this package.
                    format!(
                        "`{trait_name}` and `{name}` are both of the standard library, so no \
                         `impl` can be written here; use a type that has `{trait_name}`"
                    )
                } else {
                    // A trait with parameters gets a place for them (B7).
                    let has_params = self
                        .res
                        .traits
                        .get(&missing)
                        .is_some_and(|info| !info.params.is_empty());
                    let head = if has_params {
                        format!("{trait_name}<...>")
                    } else {
                        trait_name.clone()
                    };
                    let place = if matches!(self.subst.shallow(&ty), Type::Con(TyCon::Named(_), _))
                    {
                        " or to the type"
                    } else {
                        ""
                    };
                    format!(
                        "write `impl {head} for {name} = {{ ... }}` next to `{trait_name}`{place}"
                    )
                };
                self.report(diagnostic.with_help(help));
                false
            }
            Err(Mismatch::Args {
                ty,
                of,
                known,
                args,
            }) => {
                let label = self.res.trait_label(of);
                let types: Vec<&Type> = std::iter::once(&ty).chain(&known).chain(&args).collect();
                let shown = self.show(&types);
                let (known_as, wanted) = shown[1..].split_at(known.len());
                let (known_as, wanted) = (known_as.join(", "), wanted.join(", "));
                let mut diagnostic =
                    Diagnostic::error("mismatched types", span).with_label(format!(
                        "`{}` implements `{label}<{known_as}>`, and this needs `{label}<{wanted}>`",
                        shown[0]
                    ));
                if let Some(origin) = origin {
                    diagnostic = diagnostic.with_secondary(origin.span, origin.label);
                }
                if let Some(help) = self.key_help(&known, &args) {
                    diagnostic = diagnostic.with_help(help);
                }
                self.report(diagnostic);
                false
            }
            Err(Mismatch::Ambiguous { ty, missing }) => {
                let [name] = self.show(&[&ty]).try_into().expect("one");
                let trait_name = self.res.def(missing).name.clone();
                self.report(
                    Diagnostic::error(
                        format!("cannot tell which `impl` of `{trait_name}` this needs"),
                        span,
                    )
                    .with_label(format!("`{name}` is not known well enough"))
                    .with_help("add a type annotation, such as `let xs: array<int> = ...`"),
                );
                false
            }
            Err(Mismatch::Infinite) => {
                let [expected, found] = self.show(&[expected, found]).try_into().expect("two");
                // `_`: found while one of its traits was asked, and dropped.
                let label = match expected.as_str() {
                    "_" => format!("`{found}` would have to be a part of itself"),
                    _ => format!("`{found}` would have to be `{expected}`"),
                };
                self.report(
                    Diagnostic::error("this needs a type that contains itself", span)
                        .with_label(label)
                        .with_help(
                            "a function cannot take itself as an argument, \
                             and an array cannot contain itself",
                        ),
                );
                false
            }
        }
    }

    /// `ty does not implement Trait`, or for an annotation variable, `'a
    /// might not implement Trait`.
    fn lacks(&mut self, ty: &Type, missing: Trait) -> String {
        let [name] = self.show(&[ty]).try_into().expect("one");
        match (missing, self.is_rigid(ty)) {
            (Trait::Integer, false) => format!("`{name}` is not an integer type"),
            (Trait::Integer, true) => format!("`{name}` might not be an integer type"),
            (t, false) => format!("`{name}` does not implement `{}`", t.name()),
            (t, true) => format!("`{name}` might not implement `{}`", t.name()),
        }
    }

    /// `native.hex` written by `hex build`: its `pub let` lines have a type
    /// and no body, and they call the Rust crate (T108).
    fn native_binding(&self) -> bool {
        self.res.native_crate(self.file).is_some()
    }

    /// Reports each item seen outside its file whose type names a type
    /// that is not (§9, R22): a `pub` function that returns a private
    /// record would hand out its fields, and a `pub` record with a field
    /// of a private type would too. `outer` is what the modules around
    /// `items` allow; an `opaque` type hides what it is made of.
    fn exposed(&mut self, items: &[Item], outer: Visibility) {
        fn rank(v: Visibility) -> u8 {
            match v {
                Visibility::Private => 0,
                Visibility::Package => 1,
                Visibility::Public => 2,
            }
        }
        for item in items {
            let seen = if rank(item.visibility) < rank(outer) {
                item.visibility
            } else {
                outer
            };
            if let ItemKind::Module { items, .. } = &item.kind {
                self.exposed(items, seen);
                continue;
            }
            if seen == Visibility::Private {
                continue;
            }
            let bound = match &item.kind {
                ItemKind::Let(binding) => pattern_names(&binding.pattern),
                _ => Vec::new(),
            };
            let mut names: Vec<(&Name, Vec<Type>)> = Vec::new();
            match &item.kind {
                ItemKind::Let(_) => names.extend(bound.iter().map(|name| (name, Vec::new()))),
                ItemKind::LetRec(bindings) => {
                    names.extend(bindings.iter().map(|b| (&b.name, Vec::new())));
                }
                ItemKind::LetDecl { name, .. } => names.push((name, Vec::new())),
                ItemKind::Trait { members, .. } => {
                    names.extend(members.iter().filter_map(|member| match &member.kind {
                        ItemKind::LetDecl { name, .. } => Some((name, Vec::new())),
                        ItemKind::Let(binding) => match &binding.pattern.kind {
                            PatternKind::Var(name) => Some((name, Vec::new())),
                            _ => None,
                        },
                        _ => None,
                    }));
                }
                ItemKind::Type(type_item) if !type_item.opaque => {
                    names.extend(type_item.defs.iter().map(|def| (&def.name, Vec::new())));
                }
                _ => {}
            }
            for (name, types) in &mut names {
                let Some(&id) = self.res.bindings.get(&name.span) else {
                    continue;
                };
                if let Some(scheme) = self.out.def_types.get(&id) {
                    types.push(scheme.ty.clone());
                }
                match self.out.types.get(&id).map(|decl| &decl.body) {
                    Some(DeclBody::Alias(ty)) => types.push(ty.clone()),
                    Some(DeclBody::Record(fields)) => {
                        types.extend(fields.iter().map(|field| field.ty.clone()));
                    }
                    Some(DeclBody::Variant(ctors)) => {
                        for ctor in ctors {
                            match &ctor.payload {
                                CtorPayload::Tuple(payload) => {
                                    types.extend(payload.iter().cloned())
                                }
                                CtorPayload::Record => {
                                    if let Some(DeclBody::Record(fields)) =
                                        self.out.types.get(&ctor.id).map(|decl| &decl.body)
                                    {
                                        types.extend(fields.iter().map(|field| field.ty.clone()));
                                    }
                                }
                                CtorPayload::None => {}
                            }
                        }
                    }
                    None => {}
                }
            }
            for (name, types) in names {
                // The runtime calls `main`, no other file does: its error
                // type may stay in its file.
                if name.text == "main" && matches!(item.kind, ItemKind::Let(_)) {
                    continue;
                }
                let mut hidden: Option<DefId> = None;
                for ty in &types {
                    let ty = self.subst.resolve(ty);
                    self.less_visible(&ty, rank(seen), &mut hidden);
                }
                let Some(hidden) = hidden else {
                    continue;
                };
                let private = self.res.def(hidden);
                let (marker, reach) = match seen {
                    Visibility::Public => ("pub", "other packages"),
                    _ => ("pub(package)", "other files"),
                };
                let (text, hides) = (&name.text, &private.name);
                let wider = if private.visibility == Visibility::Private {
                    "private to this file"
                } else {
                    "seen in this package only"
                };
                let mut diagnostic = Diagnostic::error(
                    format!(
                        "`{text}` is `{marker}`, but its type names `{hides}`, which is {wider}"
                    ),
                    name.span,
                )
                .with_label(format!("{reach} would get a `{hides}` they cannot name"))
                .with_help(format!(
                    "mark `{hides}` as `{marker}` too, or as `{marker} opaque` to keep what it \
                     is made of to this file; or take `{marker}` off `{text}`"
                ));
                if let Some(at) = private.span {
                    if private.file == self.file {
                        diagnostic =
                            diagnostic.with_secondary(at, format!("`{hides}` is declared here"));
                    }
                }
                self.report(diagnostic);
            }
        }
    }

    /// The first type named in `ty` that is seen less widely than `seen`,
    /// among the types of this file's package.
    fn less_visible(&self, ty: &Type, seen: u8, found: &mut Option<DefId>) {
        if found.is_some() {
            return;
        }
        match ty {
            Type::Con(con, args) => {
                if let TyCon::Named(id) = con {
                    let def = self.res.def(*id);
                    let rank = match def.visibility {
                        Visibility::Private => 0,
                        Visibility::Package => 1,
                        Visibility::Public => 2,
                    };
                    // A type variable of a declaration is a definition too.
                    if rank < seen && matches!(def.kind, DefKind::Type) && def.span.is_some() {
                        *found = Some(*id);
                        return;
                    }
                }
                for arg in args {
                    self.less_visible(arg, seen, found);
                }
            }
            Type::Tuple(elements) => {
                for element in elements {
                    self.less_visible(element, seen, found);
                }
            }
            Type::Fun(params, ret) => {
                for param in params {
                    self.less_visible(&param.ty, seen, found);
                }
                self.less_visible(ret, seen, found);
            }
            Type::Var(_) | Type::Error => {}
        }
    }

    /// The module and name of the stdlib type `ty`, such as `("Shared",
    /// "t")`.
    fn stdlib_type(&self, ty: &Type) -> Option<(&str, &str)> {
        let Type::Con(TyCon::Named(id), _) = ty else {
            return None;
        };
        let def = self.res.def(*id);
        if !self.res.stdlib_files.contains(&def.file) {
            return None;
        }
        let module = self.res.file_modules.get(def.file as usize)?;
        Some((module.as_str(), def.name.as_str()))
    }

    /// What a value of `ty` is, if it is one the runtime keeps, which has
    /// no Eq, Ord or Hash: `Shared` (D56), or a channel's end (T71).
    fn handle(&self, ty: &Type) -> Option<Handle> {
        match self.stdlib_type(ty)? {
            ("Shared", "t") => Some(Handle::Shared),
            ("Channel", "sender" | "receiver") => Some(Handle::Channel),
            _ => None,
        }
    }

    /// What the runtime keeps that the declared type `ty` holds somewhere,
    /// which makes it incomparable rather than a function.
    fn holds_handle(&self, ty: &Type, seen: &mut HashSet<DefId>) -> Option<Handle> {
        if let Some(handle) = self.handle(ty) {
            return Some(handle);
        }
        match ty {
            Type::Con(TyCon::Named(id), args) => {
                if let Some(handle) = args.iter().find_map(|arg| self.holds_handle(arg, seen)) {
                    return Some(handle);
                }
                if !seen.insert(*id) {
                    return None;
                }
                let decl = self.out.types.get(id)?;
                match &decl.body {
                    DeclBody::Alias(ty) => self.holds_handle(ty, seen),
                    DeclBody::Record(fields) => fields
                        .iter()
                        .find_map(|field| self.holds_handle(&field.ty, seen)),
                    DeclBody::Variant(ctors) => ctors.iter().find_map(|ctor| match &ctor.payload {
                        CtorPayload::None => None,
                        CtorPayload::Tuple(types) => {
                            types.iter().find_map(|ty| self.holds_handle(ty, seen))
                        }
                        CtorPayload::Record => {
                            self.holds_handle(&Type::Con(TyCon::Named(ctor.id), Vec::new()), seen)
                        }
                    }),
                }
            }
            Type::Con(_, args) | Type::Tuple(args) => {
                args.iter().find_map(|arg| self.holds_handle(arg, seen))
            }
            _ => None,
        }
    }

    /// Whether an `impl` for `ty` may be written outside the standard
    /// library: a named type of a package, or a type not known yet.
    fn own_type(&mut self, ty: &Type) -> bool {
        match self.subst.shallow(ty) {
            Type::Con(TyCon::Named(id), _) => {
                let file = self.res.def(id).file;
                file != PRELUDE_FILE && !self.res.stdlib_files.contains(&file)
            }
            Type::Var(_) => true,
            _ => false,
        }
    }

    fn is_rigid(&mut self, ty: &Type) -> bool {
        matches!(self.subst.shallow(ty), Type::Var(var) if self.subst.is_rigid(var))
    }

    /// Where to ask that the type parameter `name` has `trait_name`.
    fn where_help(&self, name: &str, trait_name: &str) -> String {
        if !self.attribute_vars.is_empty() {
            return format!(
                "a type asks nothing of its `{name}`, so an attribute on it cannot need \
                 `{trait_name}` of it: write the attribute on a type that says what `{name}` is"
            );
        }
        let place = match &self.derive {
            Some(derive) if derive.attribute.is_some() => {
                return format!(
                    "add `where {name}: {trait_name}` to the attribute itself, after the type it \
                     returns, as in `(x: {name}): int where {name}: {trait_name} => ...`: the \
                     `where` of the derive is not the attribute's"
                );
            }
            Some(_) if name == "self" => {
                return format!(
                    "the `where` of a derive names only `'field`, so nothing says that the type \
                     has `{trait_name}`: use its fields, as in `Fields.map(value, f => ...)`, or \
                     write the `impl` by hand for the types that have it"
                );
            }
            Some(_) => "after the head of the derive",
            None if self.in_impl => "after the type of the `impl`",
            None => "to the function's signature",
        };
        format!("add `where {name}: {trait_name}` {place}")
    }

    /// How to fix `ty` lacking `missing`, used by the operator `op`.
    fn trait_help(&mut self, ty: &Type, missing: Trait, op: Option<BinaryOp>) -> String {
        if self.is_rigid(ty) && missing != Trait::Integer {
            let [name] = self.show(&[ty]).try_into().expect("one");
            return self.where_help(&name, missing.name());
        }
        let ty = self.subst.shallow(ty);
        if let Some(help) = self.impl_help(&ty, missing) {
            return help;
        }
        match missing {
            Trait::Integer => "the wrapping operators `+%`, `-%` and `*%` work only on integer \
                               types; use `+`, `-` or `*` otherwise"
                .to_string(),
            Trait::Num if op == Some(BinaryOp::Add) && ty == Type::con(TyCon::String) => {
                "there is no concatenation operator; build strings with interpolation, \
                 as in `${a}${b}`"
                    .to_string()
            }
            Trait::Num => "`Num` (for `+`, `-`, `*`, `/`, `%` and unary `-`) is implemented \
                           by the number types, such as `int` and `float`"
                .to_string(),
            _ if self.handle(&ty).is_some() => match self.handle(&ty) {
                Some(Handle::Shared) => "`Shared` values cannot be compared or hashed; \
                                         compare the values `Shared.get` gives instead"
                    .to_string(),
                _ => "the ends of a channel cannot be compared or hashed".to_string(),
            },
            _ if self.holds_handle(&ty, &mut HashSet::new()).is_some() => {
                let [name] = self.show(&[&ty]).try_into().expect("one");
                match self.holds_handle(&ty, &mut HashSet::new()) {
                    Some(Handle::Shared) => format!(
                        "`{name}` holds a `Shared` value, which cannot be compared or hashed; \
                         compare the values `Shared.get` gives instead"
                    ),
                    _ => format!(
                        "`{name}` holds the end of a channel, which cannot be compared or hashed"
                    ),
                }
            }
            _ => {
                "functions cannot be compared or hashed; compare their results instead".to_string()
            }
        }
    }

    /// The `impl` that would give the program's own type `ty` the trait
    /// `missing` (T101), or the one D78 asks for.
    fn impl_help(&mut self, ty: &Type, missing: Trait) -> Option<String> {
        let Type::Con(TyCon::Named(id), _) = ty else {
            return None;
        };
        if self.res.stdlib_files.contains(&self.res.def(*id).file) {
            return None;
        }
        let resolved = self.subst.resolve(ty);
        let [name] = self.show(&[ty]).try_into().expect("one");
        let t = missing.name();
        let own_eq = self.subst.builtin_impl(Trait::Eq, &resolved).is_some();
        match missing {
            Trait::Ord | Trait::Hash if own_eq => Some(format!(
                "`{name}` has its own `Eq`, so it needs its own `{t}` too: write `impl {t} for \
                 {name} = {{ ... }}` next to the type"
            )),
            Trait::Num => Some(format!(
                "write `impl Num for {name} = {{ ... }}` next to the type to use `+`, `-`, \
                 `*`, `/`, `%` and unary `-` on it"
            )),
            Trait::Ord | Trait::Hash if self.own_eq_inside(*id, missing).is_some() => {
                let inner = self.own_eq_inside(*id, missing).expect("checked");
                let inner = self.res.def(inner).name.clone();
                Some(format!(
                    "`{name}` holds `{inner}`, which has its own `Eq` but no `{t}` to go with it: \
                     write `impl {t} for {inner} = {{ ... }}`, or for `{name}`"
                ))
            }
            Trait::Eq | Trait::Ord | Trait::Hash if self.named_no_eq(ty) => {
                self.no_eq_help(ty, missing)
            }
            Trait::Eq | Trait::Ord | Trait::Hash
                if self.subst.incomparable.contains(id)
                    && self.holds_handle(ty, &mut HashSet::new()).is_none() =>
            {
                Some(format!(
                    "`{name}` holds a function, which cannot be compared or hashed; write \
                     `impl {t} for {name} = {{ ... }}` to compare it another way"
                ))
            }
            _ => None,
        }
    }

    /// A declared type that `id` holds through its fields, with its own
    /// `impl Eq` and no `impl` of `missing` (D78).
    fn own_eq_inside(&self, id: DefId, missing: Trait) -> Option<DefId> {
        let has_impl = |t: Trait, id: DefId| {
            (self.subst.builtin_impls.iter())
                .any(|(of, s)| *of == t && matches!(s.ty, Type::Con(TyCon::Named(i), _) if i == id))
        };
        let mut stack = vec![id];
        let mut seen = HashSet::new();
        while let Some(at) = stack.pop() {
            if !seen.insert(at) {
                continue;
            }
            if at != id && has_impl(Trait::Eq, at) && !has_impl(missing, at) {
                return Some(at);
            }
            let Some(decl) = self.out.types.get(&at) else {
                continue;
            };
            let mut held = Vec::new();
            match &decl.body {
                DeclBody::Alias(ty) => declared_in(ty, &mut held),
                DeclBody::Record(fields) => {
                    fields.iter().for_each(|f| declared_in(&f.ty, &mut held))
                }
                DeclBody::Variant(ctors) => {
                    for ctor in ctors {
                        match &ctor.payload {
                            CtorPayload::Tuple(types) => {
                                types.iter().for_each(|t| declared_in(t, &mut held))
                            }
                            CtorPayload::Record => held.push(ctor.id),
                            CtorPayload::None => {}
                        }
                    }
                }
            }
            stack.extend(held);
        }
        None
    }

    /// Requires the operand of `op` at `span` to implement `traits`.
    /// Returns whether it does.
    fn require(
        &mut self,
        ty: &Type,
        traits: Traits,
        span: Span,
        op: &str,
        op_span: Span,
        binary: Option<BinaryOp>,
    ) -> bool {
        let made = self.subst.made();
        let (inner, missing) = match self.subst.require(ty, traits, span) {
            Ok(()) => return true,
            Err(Mismatch::Trait { ty, missing }) => (ty, missing),
            Err(mismatch) => {
                self.unfit_impl(ty, traits, &mismatch, span, op);
                // Nothing will say what the variables of the `impl` are.
                self.subst.poison_since(made);
                return false;
            }
        };
        let [outer, inner_name] = self.show(&[ty, &inner]).try_into().expect("two");
        let label = if outer == inner_name {
            self.lacks(&inner, missing)
        } else if missing == Trait::Integer {
            format!("it contains `{inner_name}`, which is not an integer type")
        } else {
            let t = missing.name();
            format!("it contains `{inner_name}`, which does not implement `{t}`")
        };
        let needs = match missing {
            Trait::Integer => "an integer type".to_string(),
            t => format!("`{}`", t.name()),
        };
        let help = self
            .index_help(span, ty)
            .unwrap_or_else(|| self.trait_help(&inner, missing, binary));
        let mut diagnostic =
            Diagnostic::error(format!("cannot use `{op}` on `{outer}`"), span).with_label(label);
        if op_span != span {
            diagnostic = diagnostic.with_secondary(op_span, format!("`{op}` needs {needs}"));
        }
        self.report(diagnostic.with_help(help));
        false
    }

    /// Reports that `op` at `span` cannot use an `impl` of one of `traits`
    /// for `ty`: what the `impl` asks for is not there, or it is for only
    /// some of the types that `ty` can be.
    fn unfit_impl(&mut self, ty: &Type, traits: Traits, mismatch: &Mismatch, span: Span, op: &str) {
        let [outer] = self.show(&[ty]).try_into().expect("one");
        let error = Diagnostic::error(format!("cannot use `{op}` on `{outer}`"), span);
        let error = match mismatch {
            Mismatch::Declared { ty, missing } | Mismatch::Ambiguous { ty, missing } => {
                let [inner] = self.show(&[ty]).try_into().expect("one");
                let name = self.res.trait_label(*missing);
                let help = match self.is_rigid(ty) {
                    true => self.where_help(&inner, &name),
                    false => format!("write `impl {name} for {inner} = {{ ... }}`"),
                };
                error
                    .with_label(format!("its `impl` needs `{inner}` to implement `{name}`"))
                    .with_help(help)
            }
            _ => {
                let resolved = self.subst.resolve(ty);
                let of_this =
                    (traits.iter()).find(|t| self.subst.builtin_impl(*t, &resolved).is_some());
                let (what, name) = match of_this {
                    Some(name) => ("this", Some(name)),
                    // A type that this one holds, whose `impl` is of the
                    // trait asked for when that is only one.
                    None => (
                        "one in this",
                        traits.iter().next().filter(|_| traits.iter().count() == 1),
                    ),
                };
                let of = name.map_or(String::new(), |t| format!(" of `{}`", t.name()));
                error
                    .with_label(format!(
                        "an `impl`{of} is for only some of the types that {what} can be"
                    ))
                    .with_help(
                        "add what the `where` of that `impl` asks for to the function's `where`, \
                         or write the type that the `impl` is for",
                    )
            }
        };
        self.report(error);
    }

    /// Why an `opaque` alias in `xs` is not what it stands for in `ys`, in
    /// its own file too.
    fn key_help(&mut self, xs: &[Type], ys: &[Type]) -> Option<String> {
        let alias = self.subst.kept_apart(xs, ys)?;
        let DeclBody::Alias(body) = self.out.types.get(&alias)?.body.clone() else {
            return None;
        };
        let name = self.res.type_path(alias, self.file);
        let [body] = self.show(&[&body]).try_into().expect("one");
        Some(format!(
            "an `impl` of `Eq` or `Hash` can tell `{name}` from `{body}`, so in a key of a `Map` \
             or a `Set` they are two types, in this file too; use one of them for all the keys"
        ))
    }

    /// Why an annotation variable such as `'a` cannot be `other`.
    fn rigid_help(&mut self, var: TyVar, other: &Type) -> String {
        let other_is_rigid = matches!(other, Type::Var(o) if self.subst.is_rigid(*o));
        let [var, other] = self
            .show(&[&Type::Var(var), other])
            .try_into()
            .expect("two");
        if other_is_rigid {
            format!("`{var}` and `{other}` can be different types; use one name if they must be the same")
        } else {
            format!(
                "`{var}` stands for any type the caller chooses, so the code cannot assume \
                 it is `{other}`; write `{other}` instead of `{var}` if only `{other}` is meant"
            )
        }
    }

    // Items and bindings.

    /// Declares the traits, the `impl` heads and the types of `items`, with
    /// what the types derive, before any value is checked. Its errors wait
    /// for [`Checker::items`].
    fn declarations(&mut self, items: &[Item]) {
        // Traits first, so an `impl` above its trait knows it (T99), and one
        // outside the module of the trait, then the heads of `impl`s, so
        // code above an `impl` uses it (T100). What they name of the types
        // below them is an alias or takes type arguments, which has to be
        // known here.
        let reported = self.out.diagnostics.len();
        let early = self.types_below(items);
        self.trait_items(items);
        for id in early {
            self.out.types.remove(&id);
        }
        self.heads_and_types(items, reported);
    }

    /// Declares the traits of `items`, and of the modules in it.
    fn trait_items(&mut self, items: &[Item]) {
        for item in items {
            match &item.kind {
                ItemKind::Trait { name, members, .. } => {
                    self.type_vars.clear();
                    self.trait_item(name, members);
                }
                ItemKind::Module { items, .. } => self.trait_items(items),
                _ => {}
            }
        }
    }

    /// The rest of [`Checker::declarations`], once every trait is declared.
    /// The errors since `reported` are of `items` too.
    fn heads_and_types(&mut self, items: &[Item], reported: usize) {
        let stdlib = self.res.stdlib_files.contains(&self.file);
        let early = self.types_below(items);
        for item in items {
            if let ItemKind::Impl {
                trait_ref,
                for_type,
                bounds,
                ..
            } = &item.kind
            {
                self.type_vars.clear();
                self.impl_head(trait_ref, for_type, bounds);
            }
        }
        // Each is declared below, with its body.
        for id in early {
            self.out.types.remove(&id);
        }
        if !stdlib {
            self.note_later_types(items);
        }
        self.type_vars.clear();
        self.derived_impl_heads(items);
        if items
            .iter()
            .any(|item| matches!(item.kind, ItemKind::Impl { .. }))
        {
            self.mark_lacks();
        }
        self.mark_conditional();
        if let Some(first) = items.first() {
            self.declared_with(Declared::Heads(first.span), reported);
        }
        for item in items {
            self.type_vars.clear();
            match &item.kind {
                ItemKind::Module { items, .. } => {
                    let reported = self.out.diagnostics.len();
                    self.heads_and_types(items, reported);
                }
                ItemKind::Type(type_item) => {
                    let reported = self.out.diagnostics.len();
                    self.type_item(type_item, &item.decorators);
                    for (def, decorators) in type_item.each(&item.decorators) {
                        if let Some(&id) = self.res.bindings.get(&def.name.span) {
                            let entry = (def.clone(), decorators.to_vec());
                            self.type_items.insert(id, entry);
                        }
                    }
                    // Each type of a `type rec` with its own derives (R25,
                    // D368).
                    for view in item.type_views() {
                        let ItemKind::Type(type_item) = &view.kind else {
                            continue;
                        };
                        self.type_derives(&view, type_item);
                    }
                    if self.derived_bodies {
                        self.mark_types();
                    }
                    self.declared_with(Declared::Type(item.span), reported);
                }
                _ => {}
            }
        }
    }

    /// Registers the types of `items`, and of the modules in it, as far as
    /// a trait or the head of an `impl` above them needs them: with their
    /// parameters, and what an alias stands for. Gives them; nothing when
    /// there is no trait and no `impl`.
    fn types_below(&mut self, items: &[Item]) -> Vec<DefId> {
        // The types, and whether there is a trait or an `impl`.
        fn each<'i>(items: &'i [Item], found: &mut Vec<&'i TypeItem>) -> bool {
            let mut needed = false;
            for item in items {
                match &item.kind {
                    ItemKind::Type(type_item) => found.push(type_item),
                    ItemKind::Module { items, .. } => needed |= each(items, found),
                    ItemKind::Trait { .. } | ItemKind::Impl { .. } => needed = true,
                    _ => {}
                }
            }
            needed
        }
        let mut found = Vec::new();
        if !each(items, &mut found) {
            return Vec::new();
        }
        // Their own errors come when they are declared.
        let reported = self.out.diagnostics.len();
        let mut early = Vec::new();
        for type_item in found {
            self.type_vars.clear();
            let ids = self.register_types(type_item, &[]);
            self.alias_bodies(type_item.opaque, &ids);
            early.extend(ids.into_iter().map(|(id, _)| id));
        }
        self.type_vars.clear();
        self.out.diagnostics.truncate(reported);
        early
    }

    /// Keeps the errors since `reported` for `item`.
    fn declared_with(&mut self, item: Declared, reported: usize) {
        let found = self.out.diagnostics.split_off(reported);
        if !found.is_empty() {
            self.declared.insert(item, found);
        }
    }

    /// Reports what [`Checker::declarations`] found in `item`.
    fn report_declared(&mut self, item: Declared) {
        let found = self.declared.remove(&item).unwrap_or_default();
        self.out.diagnostics.extend(found);
    }

    fn items(&mut self, items: &[Item]) {
        let stdlib = self.res.stdlib_files.contains(&self.file);
        if let Some(first) = items.first() {
            self.report_declared(Declared::Heads(first.span));
        }
        for item in items {
            self.type_vars.clear();
            self.open_seen.clear();
            if !stdlib {
                let on_type = matches!(item.kind, ItemKind::Type(_));
                self.decorators(&item.decorators, on_type);
                // Those written after `and` (R25, D368).
                if let ItemKind::Type(type_item) = &item.kind {
                    for def in type_item.defs.iter().skip(1) {
                        self.decorators(&def.decorators, true);
                    }
                }
            }
            match &item.kind {
                ItemKind::Let(binding) => {
                    if matches!(binding.pattern.kind, PatternKind::Var(_)) {
                        self.top_let = Some(binding.value.span);
                    }
                    self.let_binding(binding);
                    self.top_let = None;
                    if let PatternKind::Var(name) = &binding.pattern.kind {
                        self.note_open_value(name);
                    }
                }
                ItemKind::LetRec(bindings) => self.let_rec(bindings),
                ItemKind::LetDecl {
                    name,
                    annotation,
                    bounds,
                } => {
                    let native = self.native_binding();
                    if native && !matches!(annotation.kind, TypeExprKind::Function { .. }) {
                        let text = &name.text;
                        self.report(
                            Diagnostic::error(format!("`{text}` is not a function"), name.span)
                                .with_label("a native binding is a function")
                                .with_help(format!("write `pub let {text}: a => b`")),
                        );
                    }
                    if !stdlib && !native {
                        let text = &name.text;
                        self.report(
                            Diagnostic::error(format!("`{text}` has no value"), name.span)
                                .with_label("declared without `=`")
                                .with_help(format!(
                                    "only the standard library declares values without a body; \
                                     write `let {text}: ... = value`"
                                )),
                        );
                    }
                    let ty = self.type_expr(annotation);
                    for bound in bounds {
                        let name = bound.trait_name.last().text.as_str();
                        let (Some(t), Some(id)) =
                            (Trait::from_name(name), self.res.uses.get(&bound.var.span))
                        else {
                            continue;
                        };
                        if let Type::Var(var) = self.rigid(*id) {
                            self.subst.add_bound(var, t);
                        }
                    }
                    self.bind_def(name.span, ty);
                    self.generalize(&[name.span]);
                }
                ItemKind::Module { items, .. } => self.items(items),
                ItemKind::Type(type_item) => {
                    if !stdlib {
                        self.field_decorators(type_item, &item.decorators);
                    }
                    self.report_declared(Declared::Type(item.span));
                }
                ItemKind::Trait { .. } => {}
                ItemKind::Derive(derive) => self.derive_block(derive),
                ItemKind::Impl {
                    trait_ref, items, ..
                } => self.impl_item(trait_ref, items),
                // The resolver handles `open` and `include`.
                ItemKind::Open(_) | ItemKind::Include(_) => {}
            }
        }
        if !stdlib {
            self.reference_cycles(items);
        }
    }

    /// The derives a type asks for, each on its own, in no order, and only
    /// those written (D152): one that fails leaves the others.
    fn type_derives(&mut self, item: &Item, type_item: &TypeItem) {
        let mut done = Vec::new();
        for (derive_id, derive, span) in self.res.derives(&item.decorators) {
            if done.contains(&derive) {
                continue;
            }
            done.push(derive);
            match derive {
                Derive::Sql => self.derive_sql(item, type_item),
                Derive::From => self.derive_from(type_item, span),
                Derive::Flag => self.check_flags(type_item),
                Derive::Route | Derive::Table => {
                    self.derive_reflected(item, type_item, derive, span)
                }
                Derive::Contract => self.derive_contract(item, type_item, derive_id, span),
                // Its `impl` came with the heads; `Json`
                // has its keys read too (T413).
                Derive::User(t) if self.res.is_json_codec(t) => self.json_keys(item, type_item),
                Derive::User(_) => {}
            }
        }
    }

    /// A trait declared in the program (§8, T98): its name is not a
    /// built-in trait's, and each operation's type uses `self`. Each
    /// operation gets its type, generic in `self` and the trait's
    /// parameters, as a declaration without a value does.
    fn trait_item(&mut self, name: &Name, members: &[Item]) {
        let Some(&trait_id) = self.res.bindings.get(&name.span) else {
            return;
        };
        let Some(info) = self.res.traits.get(&trait_id) else {
            return;
        };
        let var = |ty: Type| match ty {
            Type::Var(var) => var,
            _ => unreachable!("a rigid variable"),
        };
        let self_var = var(self.rigid(info.self_type));
        let params = info.params.iter().map(|id| var(self.rigid(*id))).collect();
        let mut sig = TraitSig {
            self_var,
            params,
            members: Vec::new(),
        };
        let builtin = self.is_prelude(trait_id);
        if BUILT_IN_TRAITS.contains(&name.text.as_str()) && !builtin {
            let text = &name.text;
            self.report(
                Diagnostic::error(format!("`{text}` is a built-in trait"), name.span)
                    .with_label("Hex already defines this trait")
                    .with_help(format!(
                        "give your trait another name; the built-in traits are {}",
                        BUILT_IN_TRAITS.map(|t| format!("`{t}`")).join(", ")
                    )),
            );
        }
        for member in members {
            let ItemKind::LetDecl {
                name: member_name,
                annotation,
                bounds,
            } = &member.kind
            else {
                continue;
            };
            if !uses_self(annotation) {
                let (text, trait_name) = (&member_name.text, &name.text);
                self.report(
                    Diagnostic::error(
                        format!("`{text}` in trait `{trait_name}` does not use `self`"),
                        annotation.span,
                    )
                    .with_label("this type has no `self`")
                    .with_help(format!(
                        "an operation of a trait takes or gives the type that implements it: \
                         use `self` in its type, as in `let {text}: self => string`"
                    )),
                );
            }
            let ty = self.type_expr(annotation);
            for bound in bounds {
                let name = bound.trait_name.last().text.as_str();
                let (Some(t), Some(id)) =
                    (Trait::from_name(name), self.res.uses.get(&bound.var.span))
                else {
                    continue;
                };
                if let Type::Var(var) = self.rigid(*id) {
                    self.subst.add_bound(var, t);
                }
            }
            if let Some(&id) = self.res.bindings.get(&member_name.span) {
                sig.members.push((id, ty.clone()));
            }
            // A call through the trait needs an `impl` for `self` (T100),
            // which decides the trait's arguments. One through Eq, Ord,
            // Hash, Show or Num needs the trait as an operator does (T101).
            match self.builtin_trait(trait_id) {
                Some(t) => self.subst.add_bound(self_var, t),
                None => {
                    let params = sig.params.iter().map(|p| Type::Var(*p)).collect();
                    self.subst.add_declared(self_var, trait_id, params);
                }
            }
            self.bind_def(member_name.span, ty);
            self.generalize(&[member_name.span]);
        }
        self.out.traits.insert(trait_id, sig);
    }

    /// Whether `id` is defined in the prelude: a built-in trait (D77).
    fn is_prelude(&self, id: DefId) -> bool {
        let file = self.res.def(id).file;
        self.res.stdlib_files.contains(&file)
            && self
                .res
                .file_modules
                .get(file as usize)
                .is_some_and(|m| m.is_empty())
    }

    /// The built-in trait `Eq`, `Ord`, `Hash`, `Show` or `Num` that the
    /// prelude's trait `id` is (T101); `Iterable` and `From` work as
    /// declared traits do.
    fn builtin_trait(&self, id: DefId) -> Option<Trait> {
        if !self.is_prelude(id) {
            return None;
        }
        Trait::from_name(&self.res.def(id).name)
    }

    /// `impl Trait for type = { let ... }` (§8, T99): each operation of the
    /// trait is defined once, with the trait's type for it, `self` being
    /// the type; the `impl` is in the trait's module or the type's, and no
    /// other `impl` of the trait covers the type.
    fn impl_head(&mut self, trait_ref: &TraitRef, for_type: &TypeExpr, bounds: &[Bound]) {
        let last = trait_ref.path.last();
        let Some(&trait_id) = self.res.uses.get(&last.span) else {
            // The resolver reported it.
            return;
        };
        let Some(info) = self.res.impls.get(&trait_ref.span).cloned() else {
            return;
        };
        let for_ty = self.type_expr(for_type);
        if for_ty == Type::Error {
            // Reported with the type.
            return;
        }
        self.type_vars.insert(info.self_type, for_ty.clone());
        self.impl_bounds(trait_ref, for_type, bounds);
        let args: Vec<Type> = trait_ref.args.iter().map(|a| self.type_expr(a)).collect();
        let Some(sig) = self.out.traits.get(&trait_id).cloned() else {
            return;
        };
        let trait_name = last.text.clone();
        if args.len() != sig.params.len() {
            self.wrong_arity(&trait_name, sig.params.len(), args.len(), trait_ref.span);
            return;
        }
        let trait_args = args.clone();
        let mut map: HashMap<TyVar, Type> = sig.params.iter().copied().zip(args).collect();
        map.insert(sig.self_var, for_ty.clone());
        let head = (trait_id, for_ty.clone(), trait_args.clone());
        self.coherence(head, &trait_name, trait_ref.span, info.module);
        // As unification sees it: generic in the variables of its type,
        // with their bounds (T100).
        let scheme = self.subst.impl_scheme(&for_ty, &trait_args);
        let args = sig.params.iter().map(|p| map[p].clone()).collect();
        match self.builtin_trait(trait_id) {
            Some(t) => self.subst.builtin_impls.push((t, scheme)),
            None => self.subst.impls.push(ImplHead {
                trait_def: trait_id,
                scheme,
                args,
                record: self.out.impls.len(),
            }),
        }
        self.impl_states.insert(
            trait_ref.span,
            ImplState {
                trait_name,
                sig,
                map,
                for_ty: for_ty.clone(),
                type_vars: self.type_vars.clone(),
                index: self.out.impls.len(),
            },
        );
        self.out.impls.push(ImplRecord {
            trait_def: trait_id,
            for_type: for_ty,
            args: trait_args,
            members: Vec::new(),
            span: trait_ref.span,
            self_var: None,
        });
    }

    /// The operations of an `impl` whose head [`Checker::impl_head`]
    /// checked.
    fn impl_item(&mut self, trait_ref: &TraitRef, items: &[Item]) {
        let Some(state) = self.impl_states.remove(&trait_ref.span) else {
            return;
        };
        let ImplState {
            trait_name,
            sig,
            map,
            for_ty,
            type_vars,
            index,
        } = state;
        self.impl_vars.clear();
        for ty in type_vars.values() {
            collect_vars(ty, &mut self.impl_vars);
        }
        self.type_vars = type_vars;
        let mut members: Vec<(DefId, DefId)> = Vec::new();
        for item in items {
            match &item.kind {
                ItemKind::Let(binding) => {
                    let PatternKind::Var(name) = &binding.pattern.kind else {
                        self.report(
                            Diagnostic::error(
                                "an operation of an `impl` is defined by name",
                                binding.pattern.span,
                            )
                            .with_label("not a name")
                            .with_help(
                                "write `let name = ...`, with the name of an operation of the trait",
                            ),
                        );
                        self.let_binding(binding);
                        continue;
                    };
                    let declared = sig
                        .members
                        .iter()
                        .find(|(id, _)| self.res.def(*id).name == name.text)
                        .cloned();
                    let Some((member, ty)) = declared else {
                        let names: Vec<String> = sig
                            .members
                            .iter()
                            .map(|(id, _)| format!("`{}`", self.res.def(*id).name))
                            .collect();
                        let text = &name.text;
                        self.report(
                            Diagnostic::error(
                                format!("`{text}` is not an operation of `{trait_name}`"),
                                name.span,
                            )
                            .with_label(format!("`{trait_name}` declares no `{text}`"))
                            .with_help(format!(
                                "the operations of `{trait_name}` are {}; move a helper \
                                 outside the `impl`",
                                names.join(", ")
                            )),
                        );
                        self.let_binding(binding);
                        continue;
                    };
                    let id = self.res.bindings.get(&name.span).copied();
                    if let Some((_, first)) = members.iter().find(|(m, _)| *m == member) {
                        let text = &name.text;
                        let mut diagnostic = Diagnostic::error(
                            format!("`{text}` is defined twice in this `impl`"),
                            name.span,
                        )
                        .with_label("defined again here")
                        .with_help("remove one of them");
                        if let Some(span) = self.res.def(*first).span {
                            diagnostic = diagnostic.with_secondary(span, "first defined here");
                        }
                        self.report(diagnostic);
                    }
                    let expected = substitute(&ty, &map);
                    let declared_at = self.res.def(member).span;
                    self.impl_member(binding, &expected, &trait_name, declared_at);
                    if let Some(id) = id {
                        members.push((member, id));
                    }
                }
                ItemKind::LetRec(bindings) => {
                    for binding in bindings {
                        self.report(
                            Diagnostic::error(
                                "an operation of an `impl` cannot be `let rec`",
                                binding.name.span,
                            )
                            .with_label("defined with `let rec`")
                            .with_help(
                                "define it with `let`, and move the recursion into a function \
                                 outside the `impl`",
                            ),
                        );
                    }
                }
                // The parser reported anything else.
                _ => {}
            }
        }
        for (member, ty) in &sig.members {
            if members.iter().any(|(m, _)| m == member) {
                continue;
            }
            let expected = substitute(ty, &map);
            let [shown, for_shown] = self
                .show(&[&expected, &for_ty])
                .try_into()
                .expect("two types");
            let name = self.res.def(*member).name.clone();
            self.report(
                Diagnostic::error(
                    format!("`impl {trait_name} for {for_shown}` does not define `{name}`"),
                    trait_ref.span,
                )
                .with_label(format!("`{name}` is missing"))
                .with_help(format!("add `let {name} = ...`, of type `{shown}`")),
            );
        }
        self.out.impls[index].members = members;
    }

    /// The `where` of an `impl` (D71): traits on variables of its type or
    /// of its trait's arguments.
    fn impl_bounds(&mut self, trait_ref: &TraitRef, for_type: &TypeExpr, bounds: &[Bound]) {
        let mut vars = Vec::new();
        type_vars_in(for_type, &mut vars);
        for arg in &trait_ref.args {
            type_vars_in(arg, &mut vars);
        }
        for bound in bounds {
            let var = &bound.var.text;
            let used = vars
                .iter()
                .any(|span| self.res.uses.get(span) == self.res.uses.get(&bound.var.span));
            if !used {
                self.report(
                    Diagnostic::error(
                        format!("`{var}` is not a variable of this `impl`"),
                        bound.var.span,
                    )
                    .with_label("not in the type after `for`, nor in the trait's arguments")
                    .with_help(format!(
                        "bound a variable that the `impl` has, or remove `{var}` from `where`"
                    )),
                );
                continue;
            }
            let name: Vec<&str> = bound
                .trait_name
                .segments
                .iter()
                .map(|s| s.text.as_str())
                .collect();
            let name = name.join(".");
            let Some(id) = self.res.uses.get(&bound.var.span).copied() else {
                continue;
            };
            let Type::Var(var) = self.rigid(id) else {
                continue;
            };
            if let Some(t) = Trait::from_name(&name) {
                self.subst.add_bound(var, t);
            } else if let Some(&trait_id) = self.res.uses.get(&bound.trait_name.last().span) {
                if self.is_prelude(trait_id) {
                    self.not_in_where(&name, bound.trait_name.span);
                    continue;
                }
                let args = self.bound_args(trait_id, ITEM_LEVEL);
                self.subst.add_declared(var, trait_id, args);
            }
        }
    }

    /// The trait arguments of `where 'a: Trait`, which `where` cannot
    /// write: an annotation variable for each parameter of the trait.
    fn bound_args(&mut self, trait_id: DefId, level: u32) -> Vec<Type> {
        let params = self
            .res
            .traits
            .get(&trait_id)
            .map(|info| info.params.clone())
            .unwrap_or_default();
        params
            .iter()
            .map(|p| {
                let name = self.res.def(*p).name.clone();
                self.subst.fresh_rigid(&name, level)
            })
            .collect()
    }

    /// One operation of an `impl`: its value has the trait's type for it,
    /// which also guides inference, as an annotation does.
    fn impl_member(
        &mut self,
        binding: &Let,
        expected: &Type,
        trait_name: &str,
        declared_at: Option<Span>,
    ) {
        self.in_impl = true;
        self.subst.enter();
        if let Some(annotation) = &binding.annotation {
            let written = self.type_expr(annotation);
            let origin = declared_at
                .and_then(|span| Origin::new(span, format!("declared in `{trait_name}`")));
            self.expect(&written, annotation.span, expected, origin);
        }
        let value = self.expr_hinted(&binding.value, expected);
        let origin =
            declared_at.and_then(|span| Origin::new(span, format!("declared in `{trait_name}`")));
        self.expect(&value, binding.value.span, expected, origin);
        self.pattern(&binding.pattern, expected);
        self.subst.leave();
        self.in_impl = false;
        let mut names = Vec::new();
        names_in(&binding.pattern, &mut names);
        if is_value(&binding.value) {
            self.generalize(&names);
            return;
        }
        // Of a type with parameters, or in a derive: it would be computed
        // again at each use.
        let mut vars = Vec::new();
        collect_vars(&self.subst.resolve(expected), &mut vars);
        let Some(var) = vars.into_iter().find(|v| self.subst.is_rigid(*v)) else {
            return;
        };
        let [name] = self.show(&[&Type::Var(var)]).try_into().expect("one");
        self.report(
            Diagnostic::error(
                format!("this binding cannot be generic over `{name}`"),
                binding.pattern.span,
            )
            .with_label(format!("`{name}` would have to be one fixed type"))
            .with_secondary(
                binding.value.span,
                "this is computed once, so it has one type",
            )
            .with_help(
                "only functions, constructors and literals can be generic; make it a function in \
                 the trait, as in `let make: () => self`",
            ),
        );
    }

    /// Coherence (§8): an `impl` is in the module of its trait or of its
    /// type, and covers no type another `impl` of the trait covers.
    fn coherence(
        &mut self,
        (trait_id, for_ty, args): (DefId, Type, Vec<Type>),
        trait_name: &str,
        span: Span,
        module: Option<DefId>,
    ) {
        let for_ty = &for_ty;
        // The test file of a module is part of it, and what it declares is
        // in the module's file.
        let here = |checker: &Self, id: DefId| {
            checker.res.enclosing.get(&id).copied().flatten() == module
                && checker.sees_inside(checker.res.def(id).file)
        };
        let resolved = self.subst.resolve(for_ty);
        let type_def = match &resolved {
            Type::Con(TyCon::Named(id), _) => Some(*id),
            _ => None,
        };
        let home = type_def.is_some_and(|id| here(self, id));
        let own_type =
            type_def.is_some_and(|id| !self.res.stdlib_files.contains(&self.res.def(id).file));
        if !here(self, trait_id) && !home && self.is_prelude(trait_id) && !own_type {
            let [shown] = self.show(&[for_ty]).try_into().expect("one type");
            self.report(
                Diagnostic::error(
                    format!("a program cannot implement `{trait_name}` for `{shown}`"),
                    span,
                )
                .with_label(format!("`{trait_name}` and `{shown}` both come with Hex"))
                .with_help(format!(
                    "wrap it in a type of your own, as in `type wrapped = Wrapped({shown})`, \
                     and implement `{trait_name}` for that"
                )),
            );
        } else if !here(self, trait_id) && !home {
            let [shown] = self.show(&[for_ty]).try_into().expect("one type");
            let help = match type_def {
                Some(_) if self.is_prelude(trait_id) => format!(
                    "move it to the module of `{shown}`: an `impl` of a built-in trait lives \
                     with its type"
                ),
                Some(_) => format!(
                    "move it to the module of `{trait_name}` or of `{shown}`: a type has one \
                     `impl` of a trait, next to one of them"
                ),
                None => format!(
                    "move it to the module of `{trait_name}`: a built-in type's `impl` lives \
                     with the trait"
                ),
            };
            self.report(
                Diagnostic::error(
                    format!(
                        "this `impl` is in neither the module of `{trait_name}` nor of `{shown}`"
                    ),
                    span,
                )
                .with_label("in another module")
                .with_help(help),
            );
        }
        // A type has one `impl` of a trait, except `From`: one for each
        // type it converts (T101).
        let by_args = self.prelude_trait("From") == Some(trait_id);
        let args: Vec<Type> = args.iter().map(|a| self.subst.resolve(a)).collect();
        let earlier = self
            .out
            .impls
            .iter()
            .find(|i| {
                let args = i.args.iter().zip(&args).filter(|_| by_args);
                i.trait_def == trait_id
                    && overlap(std::iter::once((&i.for_type, &resolved)).chain(args))
            })
            .map(|i| i.span);
        if let Some(first) = earlier {
            let [shown] = self.show(&[for_ty]).try_into().expect("one type");
            let named = if by_args {
                let shown: Vec<String> = self.show(&args.iter().collect::<Vec<_>>());
                format!("{trait_name}<{}>", shown.join(", "))
            } else {
                trait_name.to_string()
            };
            self.report(
                Diagnostic::error(
                    format!("`{named}` is implemented twice for `{shown}`"),
                    span,
                )
                .with_label("implemented again here")
                .with_secondary(first, "first implemented here")
                .with_help(if by_args {
                    format!("remove one of them: a program has one `impl` of `{named}` for a type")
                } else {
                    "remove one of them: a program has one `impl` of a trait for a type".to_string()
                }),
            );
        }
    }

    /// Checks the decorators of an item: `@deriving(...)` with the derives
    /// it names (D151, D152), the attributes of those derives on the type,
    /// as `@Json.case`, and `@noShow`, `@noEq` (T102) and `@noWildcard`
    /// (D267 (v)) on a type.
    fn decorators(&mut self, decorators: &[Decorator], on_type: bool) {
        let mut seen: Vec<(DefId, Span)> = Vec::new();
        for decorator in decorators {
            let name: Vec<&str> = decorator
                .name
                .segments
                .iter()
                .map(|n| n.text.as_str())
                .collect();
            let name = name.join(".");
            if is_bare_type_attribute(&name) {
                if !on_type {
                    self.unsupported_decorator(&name, decorator.span);
                } else if decorator.args.is_some() {
                    self.report(
                        Diagnostic::error(format!("`@{name}` takes no arguments"), decorator.span)
                            .with_label("nothing goes in the parentheses")
                            .with_help(format!("write `@{name}` above the type")),
                    );
                }
                continue;
            }
            if on_type && !is_language(decorator) {
                self.derive_attribute(decorator, decorators, Place::Type);
                continue;
            }
            if !is_deriving(decorator) {
                self.unsupported_decorator(&name, decorator.span);
                continue;
            }
            if !on_type {
                self.report(
                    Diagnostic::error("`@deriving` belongs on a type", decorator.span)
                        .with_label("not a type")
                        .with_help("write `@deriving(Json)` on the line above a type"),
                );
                continue;
            }
            match decorator.args.as_deref() {
                None | Some([]) => self.report(
                    Diagnostic::error("`@deriving` needs a derive", decorator.span)
                        .with_label("nothing to derive")
                        .with_help("name one, as in `@deriving(Json)`"),
                ),
                Some(args) => {
                    for arg in args {
                        self.deriving_arg(arg, &mut seen);
                    }
                }
            }
        }
    }

    /// One name in `@deriving(...)` (D151): a trait or a module that
    /// declares a derive, each once (D152).
    fn deriving_arg(&mut self, arg: &Expr, seen: &mut Vec<(DefId, Span)>) {
        let path = match &arg.kind {
            ExprKind::Constructor(path) => path,
            ExprKind::Var(path) => {
                let text = path.last().text.as_str();
                let diagnostic = if let Some(new) = Derive::renamed(text) {
                    Diagnostic::error(format!("unknown derive `{text}`"), arg.span)
                        .with_label(format!("now written `{new}`"))
                        .with_help(format!(
                            "write `@deriving({new})`: a derive is named by its trait or \
                             module (§8)"
                        ))
                } else if matches!(text, "eq" | "ord" | "hash" | "show") {
                    Diagnostic::error(format!("`{text}` needs no deriving"), arg.span)
                        .with_label("automatic")
                        .with_help("Eq, Ord, Hash and Show come with every type (§8); remove it")
                } else {
                    Diagnostic::error(format!("unknown derive `{text}`"), arg.span)
                        .with_label("not a derive")
                        .with_help(
                            "a derive is named by its trait or module, as in \
                             `@deriving(Json)`; Hex derives `From`, `Json`, `Sql`, `Flag`, \
                             `Http.Route`, `Query.Table` and `Http.Contract` (§8)",
                        )
                };
                self.report(diagnostic);
                return;
            }
            _ => {
                self.report(
                    Diagnostic::error("expected the name of a derive", arg.span)
                        .with_label("not a name")
                        .with_help("write `@deriving(Json)`"),
                );
                return;
            }
        };
        // Not found: already reported.
        let Some(&id) = self.res.derive_uses.get(&path.span) else {
            return;
        };
        let text = path
            .segments
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>()
            .join(".");
        if self.res.derive_of(id).is_none() {
            let def = self.res.def(id);
            let stdlib = def.file == PRELUDE_FILE || self.res.stdlib_files.contains(&def.file);
            let diagnostic = if def.kind == DefKind::Trait
                && stdlib
                && matches!(def.name.as_str(), "Eq" | "Ord" | "Hash" | "Show")
            {
                Diagnostic::error(format!("`{text}` needs no deriving"), arg.span)
                    .with_label("automatic")
                    .with_help("Eq, Ord, Hash and Show come with every type (§8); remove it")
            } else if def.kind == DefKind::Trait {
                Diagnostic::error(format!("`{text}` is not a derive"), arg.span)
                    .with_label("a trait without a derive")
                    .with_help(format!(
                        "write one beside the trait, as `derive {text} for record = {{ ... }}`, \
                         or implement it for this type with `impl {text} for ... = {{ ... }}` \
                         (§8)"
                    ))
            } else if !stdlib && Derive::NAMES.contains(&def.name.as_str()) {
                Diagnostic::error(format!("`{text}` is not a derive"), arg.span)
                    .with_label("a module of this package, which declares no derive")
                    .with_help(if def.name == "Json" {
                        "this package's `Json` hides the core one; rename its file".to_string()
                    } else {
                        let lower = def.name.to_lowercase();
                        format!(
                            "this package's `{text}` hides the built-in one; name the built-in \
                             in `hex.toml`, as `[modules]` `Hex{text} = \"hex/{lower}\"`, and \
                             derive `Hex{text}`"
                        )
                    })
            } else if def.kind == DefKind::Module && !self.module_derives(id).is_empty() {
                let traits: Vec<String> = (self.module_derives(id).iter())
                    .map(|t| format!("`{text}.{}`", self.res.def(*t).name))
                    .collect();
                Diagnostic::error(format!("`{text}` is not a derive"), arg.span)
                    .with_label("a module with the derives of several traits")
                    .with_help(format!("name one by its trait: {}", or_list(&traits)))
            } else {
                Diagnostic::error(format!("`{text}` is not a derive"), arg.span)
                    .with_label("a module that declares no derive")
                    .with_help(
                        "Hex derives `From`, `Json`, `Sql`, `Flag`, `Http.Route`, \
                         `Query.Table` and `Http.Contract` (§8)",
                    )
            };
            self.report(diagnostic);
            return;
        }
        if let Some((_, first)) = seen.iter().find(|(seen, _)| *seen == id) {
            self.report(
                Diagnostic::error(format!("`{text}` is derived twice"), arg.span)
                    .with_label("derived again here")
                    .with_secondary(*first, "first derived here")
                    .with_help("remove one of them: a type has each derive once"),
            );
            return;
        }
        seen.push((id, arg.span));
    }

    /// The traits whose derives the module `id` declares (D329), in order.
    fn module_derives(&self, id: DefId) -> Vec<DefId> {
        let def = self.res.def(id);
        let mut traits: Vec<DefId> = (self.res.user_derives.values())
            .filter(|d| match def.span {
                None => d.file == def.file && d.module.is_none(),
                Some(_) => d.module == Some(id),
            })
            .filter_map(|d| d.trait_def)
            .collect();
        traits.sort();
        traits.dedup();
        traits
    }

    /// An attribute named after a derive, as `@Json.key` (D151), on a type
    /// or a field whose type has `decorators`: it needs that derive on the
    /// type (D152), a name the derive has, and the right place. Without a
    /// dot, as `@key`, it is the attribute of the one derive of the type
    /// that has it (D177).
    fn derive_attribute(&mut self, decorator: &Decorator, decorators: &[Decorator], place: Place) {
        let segments = &decorator.name.segments;
        let written = segments
            .iter()
            .map(|n| n.text.as_str())
            .collect::<Vec<_>>()
            .join(".");
        let span = decorator.span;
        let attribute = segments.last().map(|n| n.text.as_str()).unwrap_or("");
        let derives = self.res.derives(decorators);
        if segments.len() == 1 {
            let owners = self.res.short_owners(&derives, attribute);
            match owners.as_slice() {
                [] => self.short_attribute_unowned(attribute, decorators, &derives, span),
                [(_, derive, at)] => {
                    let namespace = derive_written(decorators, *at);
                    self.attribute_place(&written, &namespace, *derive, place, span);
                }
                [..] => {
                    let names: Vec<String> = owners
                        .iter()
                        .map(|(_, _, at)| derive_written(decorators, *at))
                        .collect();
                    let full: Vec<String> = names
                        .iter()
                        .map(|n| format!("`@{n}.{attribute}`"))
                        .collect();
                    let names: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
                    let mut diagnostic = Diagnostic::error(
                        format!("`@{attribute}` belongs to more than one derive here"),
                        span,
                    )
                    .with_label(format!("{} each have it", and_list(&names)))
                    .with_help(format!("write {}", or_list(&full)));
                    for (_, _, at) in &owners {
                        let name = derive_written(decorators, *at);
                        diagnostic =
                            diagnostic.with_secondary(*at, format!("`{name}` has `@{attribute}`"));
                    }
                    self.report(diagnostic);
                }
            }
            return;
        }
        if !is_namespaced(decorator) {
            let first = segments[0].text.as_str();
            let diagnostic = match Derive::renamed_namespace(first) {
                Some(name) if segments.len() == 2 => {
                    let new = format!("@{name}.{attribute}");
                    let derived =
                        (derives.iter()).any(|(_, d, _)| self.builtin_name(*d) == Some(name));
                    let help = if derived {
                        format!("write `{new}`: an attribute is named after its derive (§8)")
                    } else {
                        format!("write `{new}`, with `@deriving({name})` above the type")
                    };
                    Diagnostic::error(format!("`@{written}` belongs to no derive here"), span)
                        .with_label(format!("now written `{new}`"))
                        .with_help(help)
                }
                _ => Diagnostic::error(format!("unknown attribute `@{written}`"), span)
                    .with_label("not an attribute of a derive")
                    .with_help(
                        "an attribute is named after its derive, as `@Json.key` with \
                         `@deriving(Json)`",
                    ),
            };
            self.report(diagnostic);
            return;
        }
        // Not found: already reported.
        let Some(&owner) = self.res.attribute_uses.get(&span) else {
            return;
        };
        let namespace = &written[..written.len() - attribute.len() - 1];
        let Some(derive) = self.res.derive_of(owner) else {
            self.report(
                Diagnostic::error(format!("unknown attribute `@{written}`"), span)
                    .with_label(format!("`{namespace}` is not a derive"))
                    .with_help(
                        "Hex derives `From`, `Json`, `Sql`, `Flag`, `Http.Route`, `Query.Table` \
                         and `Http.Contract` (§8)",
                    ),
            );
            return;
        };
        if !derives.iter().any(|(id, _, _)| *id == owner) {
            self.report(
                Diagnostic::error(format!("`@{written}` belongs to no derive here"), span)
                    .with_label(format!("this type does not derive `{namespace}`"))
                    .with_help(format!(
                        "add `@deriving({namespace})` above the type, or remove the attribute"
                    )),
            );
            return;
        }
        self.attribute_place(&written, namespace, derive, place, span);
    }

    /// The name a derive that comes with Hex is written with, as
    /// `Json` for the derive of `Json.Codec` (T413); `None` for one a
    /// program or package wrote.
    fn builtin_name(&self, derive: Derive) -> Option<&'static str> {
        match derive {
            Derive::User(t) if self.res.is_json_codec(t) => Some("Json"),
            Derive::User(_) => None,
            other => Some(other.name()),
        }
    }

    /// A short attribute, as `@key`, that no derive of the type has (D177).
    /// The help names the derives that have it, if any.
    fn short_attribute_unowned(
        &mut self,
        attribute: &str,
        decorators: &[Decorator],
        derives: &[(DefId, Derive, Span)],
        span: Span,
    ) {
        // `Json`, written in Hex, among the others (T413).
        let json = (self.res.user_derives.values())
            .filter(|d| d.trait_def.is_some_and(|t| self.res.is_json_codec(t)))
            .any(|d| d.attributes.iter().any(|a| a.name == attribute));
        let elsewhere: Vec<&str> = (json.then_some("Json").into_iter())
            .chain(
                (Derive::ALL.into_iter())
                    .filter(|d| d.has_attribute(attribute))
                    .map(Derive::name),
            )
            .collect();
        let diagnostic = if !elsewhere.is_empty() {
            let names: Vec<String> = elsewhere.iter().map(|d| format!("`{d}`")).collect();
            let adds: Vec<String> = (elsewhere.iter())
                .map(|d| format!("`@deriving({d})`"))
                .collect();
            let label = if derives.is_empty() {
                "this type has no derive".to_string()
            } else {
                format!("this type does not derive {}", or_list(&names))
            };
            Diagnostic::error(format!("`@{attribute}` belongs to no derive here"), span)
                .with_label(label)
                .with_help(format!(
                    "`@{attribute}` is an attribute of {}: add {} above the type, or remove \
                     the attribute",
                    or_list(&names),
                    or_list(&adds)
                ))
        } else {
            // The attributes of the derives the type has, to choose from.
            // Those of a derive written in Hex, as `Json`, too (T413).
            let mut own: Vec<String> = Vec::new();
            for (_, derive, _) in derives {
                let names: Vec<String> = match derive {
                    Derive::User(t) => (self.res.derive_blocks(*t).iter())
                        .flat_map(|b| b.attributes.iter().map(|a| a.name.clone()))
                        .collect(),
                    other => (other.attributes().iter())
                        .map(|schema| schema.name.to_string())
                        .collect(),
                };
                for name in names {
                    if !own.contains(&name) {
                        own.push(name);
                    }
                }
            }
            let known: Vec<String> = own.iter().map(|name| format!("`@{name}`")).collect();
            let near = closest(attribute, own.iter().map(String::as_str));
            let help = match (near, known.as_slice()) {
                (Some(near), _) => format!("did you mean `@{near}`?"),
                (None, []) => "Hex has `@deriving(...)`, `@noShow`, `@noEq` and `@noWildcard`, \
                               and the attributes of each derive, as `@key` with \
                               `@deriving(Json)`"
                    .to_string(),
                (None, known) => {
                    let names: Vec<String> = derives
                        .iter()
                        .map(|(_, _, at)| format!("`{}`", derive_written(decorators, *at)))
                        .collect();
                    format!(
                        "the attributes of {} are {}",
                        and_list(&names),
                        and_list(known)
                    )
                }
            };
            Diagnostic::error(format!("unknown attribute `@{attribute}`"), span)
                .with_label("not an attribute Hex knows")
                .with_help(help)
        };
        self.report(diagnostic);
    }

    /// The rest of the check of an attribute of `derive`, written
    /// `@written`, once the type has that derive: a name the derive has,
    /// in the right place. `namespace` is the derive as the type names it.
    fn attribute_place(
        &mut self,
        written: &str,
        namespace: &str,
        derive: Derive,
        place: Place,
        span: Span,
    ) {
        let attribute = written.rsplit('.').next().unwrap_or(written);
        if let Derive::User(trait_def) = derive {
            self.user_attribute_place(written, namespace, trait_def, place, span);
            return;
        }
        let known = derive.attributes();
        let here = match place {
            Place::Type => "not on the type",
            Place::Constructor => "not on a constructor",
            Place::Field => "not on a field",
        };
        // A name may be in two places (`@unique` on a field and on the
        // type, T241): the one here, or else the first.
        let schema = (known.iter())
            .find(|schema| schema.name == attribute && schema.place == place)
            .or_else(|| known.iter().find(|schema| schema.name == attribute));
        match schema {
            Some(schema) if schema.place == place => {}
            Some(schema) if schema.place == Place::Type => self.report(
                Diagnostic::error(format!("`@{written}` goes on the type"), span)
                    .with_label(here)
                    .with_help(format!("write `@{written}` on the line above the type")),
            ),
            Some(schema) if schema.place == Place::Constructor => self.report(
                Diagnostic::error(format!("`@{written}` goes on a constructor"), span)
                    .with_label(here)
                    .with_help(format!(
                        "write it before a constructor, as in `| @{written}(...) Home`"
                    )),
            ),
            Some(_) => self.report(
                Diagnostic::error(format!("`@{written}` goes on a field"), span)
                    .with_label(here)
                    .with_help(format!(
                        "write it before a field, as in `@{written}(...) name: t`"
                    )),
            ),
            None => {
                let mut names: Vec<String> = Vec::new();
                for schema in known {
                    let name = format!("`@{namespace}.{}`", schema.name);
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
                let help = match names.as_slice() {
                    [] => format!("`{namespace}` has no attributes"),
                    [one] => format!("its attribute is {one}"),
                    [init @ .., last] => {
                        format!("its attributes are {} and {last}", init.join(", "))
                    }
                };
                self.report(
                    Diagnostic::error(format!("unknown attribute `@{written}`"), span)
                        .with_label(format!("not an attribute of `{namespace}`"))
                        .with_help(help),
                );
            }
        }
    }

    /// The attributes of record fields, such as `@Json.key("id")`: each
    /// belongs to a derive the type has (D152), which reads it.
    fn field_decorators(&mut self, type_item: &TypeItem, item_decorators: &[Decorator]) {
        for (def, decorators) in type_item.each(item_decorators) {
            self.def_field_decorators(def, decorators);
        }
    }

    /// [`Self::field_decorators`] for one type, with its own decorators.
    fn def_field_decorators(&mut self, def: &TypeDef, decorators: &[Decorator]) {
        let mut entries = Vec::new();
        {
            match &def.body {
                TypeBody::Record(fields) => entries.extend(fields),
                TypeBody::Variant(constructors) => {
                    for constructor in constructors {
                        for decorator in &constructor.decorators {
                            if !is_language(decorator) {
                                self.derive_attribute(decorator, decorators, Place::Constructor);
                            } else {
                                let name = decorator.name.last().text.clone();
                                self.unsupported_decorator(&name, decorator.span);
                            }
                        }
                        if let Some(Payload::Record(fields)) = &constructor.payload {
                            entries.extend(fields);
                        }
                    }
                }
                TypeBody::Alias(_) => {}
            }
        }
        for entry in entries {
            if let RecordEntry::Field(field) = entry {
                for decorator in &field.decorators {
                    if !is_language(decorator) {
                        self.derive_attribute(decorator, decorators, Place::Field);
                    } else {
                        let name = decorator.name.last().text.clone();
                        self.unsupported_decorator(&name, decorator.span);
                    }
                }
            }
        }
    }

    fn unsupported_decorator(&mut self, name: &str, span: Span) {
        if name == "noWildcard" {
            self.report(
                Diagnostic::error("`@noWildcard` belongs on a variant type", span)
                    .with_label("not a type")
                    .with_help(
                        "write `@noWildcard` on the line above a variant, as in \
                         `type status = Cart | Paid`",
                    ),
            );
            return;
        }
        if name == "noShow" || name == "noEq" {
            self.report(
                Diagnostic::error(format!("`@{name}` belongs on a type"), span)
                    .with_label("not a type")
                    .with_help(format!(
                        "write `@{name}` on the line above a type, as in \
                         `type secret = {{value: string}}`"
                    )),
            );
            return;
        }
        let help = if name.contains('.') {
            "an attribute of a derive goes on a type that has the derive, or on its fields, \
             as `@Json.key` with `@deriving(Json)`"
        } else {
            "Hex has `@deriving(...)`, `@noShow`, `@noEq` and `@noWildcard`, and the \
             attributes of each derive, as `@Json.key`"
        };
        self.report(
            Diagnostic::error(format!("unknown attribute `@{name}`"), span)
                .with_label("not an attribute Hex knows")
                .with_help(help),
        );
    }

    fn bind_def(&mut self, span: Span, ty: Type) {
        if let Some(id) = self.res.bindings.get(&span) {
            self.out.def_types.insert(*id, Scheme::mono(ty));
            if let Some(names) = &mut self.attr_names {
                names.push(*id);
            }
        }
    }

    /// With an annotation, the names get the annotated type even when the
    /// value does not match it, so the error is not repeated at each use.
    fn let_binding(&mut self, binding: &Let) {
        if let (PatternKind::Var(name), ExprKind::Function(function)) =
            (&binding.pattern.kind, &binding.value.kind)
        {
            let test = self.res.bindings.get(&name.span);
            if test.is_some_and(|id| self.res.tests.contains(id)) && function.return_type.is_none()
            {
                self.test_function = true;
            }
        }
        self.subst.enter();
        self.lets.push((binding.value.span, self.subst.level()));
        let expected = binding.annotation.as_ref().map(|a| (a, self.type_expr(a)));
        let mut value = match &expected {
            Some((_, ty)) => self.expr_hinted(&binding.value, ty),
            None => self.expr(&binding.value),
        };
        if let Some((annotation, expected)) = expected {
            let origin = Origin::new(annotation.span, "expected because of this annotation");
            self.expect(&value, binding.value.span, &expected, origin);
            value = expected;
        }
        let errors = self.errors();
        self.pattern(&binding.pattern, &value);
        self.subst.leave();
        let ids = self.ids_in(&binding.pattern);
        self.let_names.extend(ids);
        if self.errors() == errors {
            self.check_let_pattern(binding);
        }
        if let Some(else_block) = &binding.else_block {
            // What a `let` in it is generic in is made deeper than the
            // variables that this one names.
            self.subst.enter();
            self.expr(else_block);
            self.subst.leave();
            if !self.diverges(else_block) {
                self.report(
                    Diagnostic::error(
                        "the `else` block of `let ... else` must not finish",
                        last_value_span(else_block),
                    )
                    .with_label("the block can finish here")
                    .with_help(
                        "end it with `return`, `panic(...)`, `break` or `continue`: the \
                         pattern's names have no value when it runs",
                    ),
                );
            }
        }
        self.lets.pop();
        if let PatternKind::Var(name) = &binding.pattern.kind {
            let test = self.res.bindings.get(&name.span);
            if test.is_some_and(|id| self.res.tests.contains(id)) {
                self.test_signature(binding, name, &value);
            }
            if test.is_some_and(|id| self.res.examples.iter().any(|example| example.id == *id)) {
                self.example_signature(name, &value);
            }
            if test.is_some_and(|id| self.res.benches.contains(id)) {
                self.bench_signature(name, &value);
            }
            if test.is_some_and(|id| self.res.fuzzes.contains(id)) {
                self.fuzz_signature(name, &value);
            }
            if test.is_some_and(|id| self.res.verifies.contains(id)) {
                self.verify_signature(name, &value);
            }
        }
        let mut names = Vec::new();
        names_in(&binding.pattern, &mut names);
        let changing = self.reads_changing(&binding.value, &value);
        if !binding.mutable
            && binding.else_block.is_none()
            && is_value(&binding.value)
            && changing.is_none()
        {
            self.keep_traits(binding);
            self.generalize(&names);
            for name in &names {
                let id = self.res.bindings.get(name);
                let Some(id) = id.filter(|id| self.res.tests.contains(id)).copied() else {
                    continue;
                };
                // The runner calls it with `unit` for what is still open.
                if !runs_at_unit(&self.out.def_types[&id]) {
                    self.wrong_test(&self.res.def(id).name.clone(), *name, &value);
                }
            }
            // Also variables no name holds, as in `let _ = (a, b) => a + b`.
            let scheme = self.generalize_type(&value);
            if !scheme.vars.is_empty() && !matches!(binding.pattern.kind, PatternKind::Var(_)) {
                let number = |var: &TyVar| {
                    (scheme.bounds.iter())
                        .any(|(v, traits)| v == var && traits.contains(Trait::Num))
                };
                let defaults = (scheme.vars.iter())
                    .filter(|var| !scheme.declared.iter().any(|(v, _, _)| v == *var))
                    .map(|var| match number(var) {
                        true => (*var, Type::con(TyCon::Int)),
                        false => (*var, Type::unit()),
                    })
                    .collect();
                self.out
                    .notes
                    .taken_apart
                    .insert(binding.value.span, defaults);
            }
        } else {
            // First, while its own variables are told by level.
            let once = changing.unwrap_or(match binding.mutable {
                true => binding.pattern.span,
                false => binding.value.span,
            });
            self.not_generic(&value, binding.annotation.as_ref(), &binding.value, once);
            self.subst.keep_mono(&value);
        }
    }

    /// Keeps the variables with a declared trait at one type each where
    /// `binding` takes a value apart, as in `let {f, n} = {f: x => Tag.tag(x),
    /// n: 1}`: what no name decides of a generic value is `unit`
    /// ([`Notes::taken_apart`]), which need not have the trait.
    fn keep_traits(&mut self, binding: &Let) {
        for (pattern, value) in pairs(&binding.pattern, &binding.value) {
            if matches!(pattern.kind, PatternKind::Var(_)) {
                continue;
            }
            let Some(ty) = self.out.expr_types.get(&value.span).cloned() else {
                continue;
            };
            for (var, _, _) in self.subst.generalize(&ty).declared {
                self.subst.keep_mono(&Type::Var(var));
            }
        }
    }

    /// Checks that the test `name` is `() => unit` or `() => result<unit,
    /// 'e>` (stdlib §7). Without an annotation, an error type nothing fixed
    /// is `Error.t`, which any error converts into (D42).
    fn test_signature(&mut self, binding: &Let, name: &Name, value: &Type) {
        let annotated = match &binding.value.kind {
            ExprKind::Function(function) => function.return_type.is_some(),
            _ => true,
        };
        let fits = match self.subst.resolve(value) {
            Type::Fun(params, ret) if params.is_empty() => match *ret {
                Type::Con(TyCon::Unit, _) => true,
                Type::Con(TyCon::Result, args) => {
                    if let (Type::Var(_), false, Some(error)) =
                        (self.subst.shallow(&args[1]), annotated, self.res.error_type)
                    {
                        let error = Type::Con(TyCon::Named(error), Vec::new());
                        self.expect(&error, binding.value.span, &args[1], None);
                    }
                    // The runner shows the error.
                    if !matches!(self.subst.shallow(&args[1]), Type::Var(_)) {
                        let span = name.span;
                        self.require(
                            &args[1],
                            Traits::of(&[Trait::Show]),
                            span,
                            "${}",
                            span,
                            None,
                        );
                    }
                    self.subst.unify(&args[0], &Type::unit()).is_ok()
                }
                Type::Var(_) => self.subst.unify(&ret, &Type::unit()).is_ok(),
                _ => false,
            },
            _ => false,
        };
        if !fits {
            self.wrong_test(&name.text, name.span, value);
        }
    }

    fn wrong_test(&mut self, name: &str, span: Span, value: &Type) {
        let [shown] = self.show(&[value]).try_into().expect("one");
        self.report(
            Diagnostic::error(
                format!("the test `{name}` must take nothing and give `unit` or a `result`"),
                span,
            )
            .with_label(format!("its type is `{shown}`"))
            .with_help(
                "a function named `test...` in a `.test.hex` file is a test: write it as \
                     `() => { ... }`, or return `Ok()` and use `try` (stdlib §7)",
            ),
        );
    }

    /// An example is `() => unit` (stdlib §7). Its printed output is checked
    /// against `// Output:`, so it does not return a `result`.
    fn example_signature(&mut self, name: &Name, value: &Type) {
        if self.gives_unit(value) {
            return;
        }
        let [shown] = self.show(&[value]).try_into().expect("one");
        let text = &name.text;
        self.report(
            Diagnostic::error(
                format!("the example `{text}` must take nothing and give `unit`"),
                name.span,
            )
            .with_label(format!("its type is `{shown}`"))
            .with_help(
                "a function named `example...` in a `.test.hex` file is a checked example: \
                 write `() => { ... }` and end it with `// Output:` (stdlib §7)",
            ),
        );
    }

    /// Checks that the benchmark `name` is `() => unit` (stdlib §7, T137).
    fn bench_signature(&mut self, name: &Name, value: &Type) {
        if self.gives_unit(value) {
            return;
        }
        let [shown] = self.show(&[value]).try_into().expect("one");
        let text = &name.text;
        self.report(
            Diagnostic::error(
                format!("the benchmark `{text}` must take nothing and give `unit`"),
                name.span,
            )
            .with_label(format!("its type is `{shown}`"))
            .with_help(
                "a function named `bench...` in a `.test.hex` file is a benchmark: \
                 write `() => Bench.loop(() => ...)` (stdlib §7)",
            ),
        );
    }

    /// Checks that the model check `name` is `() => Formal.report<'s, 'a,
    /// 'e>`, what `Formal.verify` returns (stdlib §7, D267 (c)).
    fn verify_signature(&mut self, name: &Name, value: &Type) {
        let fits = match self.subst.resolve(value) {
            Type::Fun(params, ret) if params.is_empty() => match self.subst.resolve(&ret) {
                Type::Error => true,
                ret => self.stdlib_type(&ret) == Some(("Formal", "report")),
            },
            Type::Error => true,
            _ => false,
        };
        if fits {
            // The runner calls it once, so it is not generic: a type
            // nothing fixed, such as the error of a `step` that never
            // rejects, is `unit`, as it is inside a test.
            let mut vars = Vec::new();
            collect_vars(&self.subst.resolve(value), &mut vars);
            for var in vars {
                if !self.subst.is_rigid(var) {
                    self.expect(&Type::unit(), name.span, &Type::Var(var), None);
                }
            }
            return;
        }
        let [shown] = self.show(&[value]).try_into().expect("one");
        let text = &name.text;
        self.report(
            Diagnostic::error(
                format!(
                    "the model check `{text}` must take nothing and give `Formal.report<'s, 'a, 'e>`"
                ),
                name.span,
            )
            .with_label(format!("its type is `{shown}`"))
            .with_help(
                "a function named `verify...` in a `.test.hex` file is a model check: end it \
                 with the report `Formal.verify(...)` returns, and the check fails when that \
                 report has a problem; if it is only a helper, give it a name that does not \
                 start with `verify` (stdlib §7)",
            ),
        );
    }

    /// Whether `value` is `() => unit`, fixing a return type nothing fixed.
    fn gives_unit(&mut self, value: &Type) -> bool {
        match self.subst.resolve(value) {
            Type::Fun(params, ret) if params.is_empty() => match self.subst.resolve(&ret) {
                Type::Con(TyCon::Unit, _) => true,
                Type::Var(_) => self.subst.unify(&ret, &Type::unit()).is_ok(),
                _ => false,
            },
            _ => false,
        }
    }

    /// Where `value`, of a type with variables left, uses a `let mut`
    /// variable from outside it. A generic value is made again at each use,
    /// where that variable may have changed, so this one has one type and is
    /// made once.
    fn reads_changing(&mut self, value: &Expr, ty: &Type) -> Option<Span> {
        let mut vars = Vec::new();
        collect_vars(&self.subst.resolve(ty), &mut vars);
        if vars.is_empty() {
            return None;
        }
        let changing = |name: &Name| {
            let def = self.res.def(*self.res.uses.get(&name.span)?);
            let outside = matches!(def.kind, DefKind::Value { mutable: true, .. })
                && (def.span)
                    .is_some_and(|at| !(value.span.start..value.span.end).contains(&at.start));
            outside.then_some(name.span)
        };
        let mut open = vec![value];
        while let Some(expr) = open.pop() {
            let named = match &expr.kind {
                ExprKind::Var(path) => changing(path.last()),
                ExprKind::Record { fields, .. } => (fields.iter())
                    .filter(|f| f.value.is_none())
                    .find_map(|f| changing(&f.name)),
                ExprKind::Call { args, .. }
                | ExprKind::Pipe {
                    args: Some(args), ..
                } => args.iter().find_map(|arg| match &arg.kind {
                    ArgKind::Labeled { label, value: None } => changing(label),
                    _ => None,
                }),
                _ => None,
            };
            if named.is_some() {
                return named;
            }
            open.extend(lambdas::children(expr));
        }
        None
    }

    /// Replaces the types of the bindings at `names` by their schemes.
    fn generalize(&mut self, names: &[Span]) {
        for span in names {
            let Some(id) = self.res.bindings.get(span) else {
                continue;
            };
            if let Some(scheme) = self.out.def_types.get(id) {
                let scheme = self.generalize_type(&scheme.ty.clone());
                self.out.def_types.insert(*id, scheme);
            }
        }
    }

    /// Generalizes `ty`. A variable that needs an integer type cannot be
    /// generic, since `where` has no way to say so.
    fn generalize_type(&mut self, ty: &Type) -> Scheme {
        let mut scheme = self.subst.generalize(ty);
        // The `'field` of an intrinsic's function is one type per field,
        // not a parameter of a `let` inside it.
        if !self.derive_fields.is_empty() {
            let fields = &self.derive_fields;
            scheme.vars.retain(|v| !fields.contains(v));
            scheme.bounds.retain(|(v, _)| !fields.contains(v));
            scheme.declared.retain(|(v, _, _)| !fields.contains(v));
        }
        self.generic.extend(&scheme.vars);
        for (var, traits) in &mut scheme.bounds {
            if !traits.contains(Trait::Integer) {
                continue;
            }
            *traits = Traits::of(&[Trait::Num]);
            self.subst.set_traits(*var, *traits);
            if let Some(span) = self.subst.origin(*var) {
                self.report(
                    Diagnostic::error("cannot tell which integer type this is", span)
                        .with_label("the wrapping operators need a known integer type")
                        .with_help("annotate the values with an integer type, such as `(a: int)`"),
                );
            }
        }
        scheme
    }

    /// A binding that is not generalized cannot keep a type variable that
    /// its own `annotation` brings, or one in its `value`: `'a` would be one
    /// fixed type, which is not what `'a` means (D5). One of the function
    /// around it is a type that its caller chose. `once` says why it has
    /// one type: `value`, the `let mut` variable it reads, or its own name,
    /// which can change.
    fn not_generic(&mut self, ty: &Type, annotation: Option<&TypeExpr>, value: &Expr, once: Span) {
        let ty = self.subst.resolve(ty);
        let mut vars = Vec::new();
        collect_vars(&ty, &mut vars);
        let own =
            |v: &TyVar| self.subst.is_rigid(*v) && self.subst.level_of(*v) > self.subst.level();
        let Some(var) = vars.into_iter().find(own) else {
            return;
        };
        // It keeps its name for what is said of the value.
        self.generic.insert(var);
        let [name] = self.show(&[&Type::Var(var)]).try_into().expect("one");
        // Without an annotation, where the value names the variable first.
        let written = || {
            (self.type_vars.iter())
                .filter(|(_, ty)| **ty == Type::Var(var))
                .filter_map(|(id, _)| self.res.def(*id).span)
                .min_by_key(|span| span.start)
        };
        // None for one of the code that a derive writes, where the value has
        // an error of its own.
        let Some(at) = annotation.map(|a| a.span).or_else(written) else {
            return;
        };
        let (why, help) = if once.start < value.span.start {
            (
                "this can change, so it has one type",
                format!("write a concrete type instead of `{name}`"),
            )
        } else if once == value.span {
            (
                "this is computed once, so it has one type",
                format!(
                    "only functions, constructors and literals can be generic; \
                     write a concrete type instead of `{name}`"
                ),
            )
        } else {
            (
                "this can change, so the value that reads it is made once, with one type",
                format!(
                    "give it to the function as an argument, or write a concrete type instead \
                     of `{name}`"
                ),
            )
        };
        self.report(
            Diagnostic::error(format!("this binding cannot be generic over `{name}`"), at)
                .with_label(format!("`{name}` would have to be one fixed type"))
                .with_secondary(once, why)
                .with_help(help),
        );
    }

    /// Every name gets a type before any body is checked, so the bodies can
    /// call each other.
    fn let_rec(&mut self, bindings: &[RecBinding]) {
        for binding in bindings {
            if !matches!(binding.value.kind, ExprKind::Function(_)) {
                self.report(
                    Diagnostic::error(
                        format!("`{}` is not written as a function", binding.name.text),
                        binding.value.span,
                    )
                    .with_label("`let rec` and its `and` define functions")
                    .with_help(format!(
                        "write a function, as in `let rec {} = n => ...`, or use `let` for a \
                         value that does not need itself",
                        binding.name.text
                    )),
                );
            }
        }
        self.subst.enter();
        self.lets.push((bindings[0].value.span, self.subst.level()));
        let types: Vec<Type> = bindings
            .iter()
            .map(|binding| {
                let ty = match (&binding.annotation, &binding.value.kind) {
                    (Some(annotation), _) => self.type_expr(annotation),
                    // What it says of its own type is known before its body
                    // calls it.
                    (None, ExprKind::Function(function)) => self.shape(function),
                    (None, _) => self.subst.fresh(),
                };
                self.bind_def(binding.name.span, ty.clone());
                ty
            })
            .collect();
        for (binding, expected) in bindings.iter().zip(&types) {
            let value = self.expr_hinted(&binding.value, expected);
            let origin = binding
                .annotation
                .as_ref()
                .and_then(|a| Origin::new(a.span, "expected because of this annotation"));
            self.expect(&value, binding.value.span, expected, origin);
        }
        self.subst.leave();
        self.lets.pop();
        let once = (bindings.iter().zip(&types)).find_map(|(b, ty)| {
            let changing = self.reads_changing(&b.value, ty);
            changing.or((!is_value(&b.value)).then_some(b.value.span))
        });
        let Some(once) = once else {
            let names: Vec<Span> = bindings.iter().map(|b| b.name.span).collect();
            self.generalize(&names);
            self.group_vars(&names);
            return;
        };
        for (binding, ty) in bindings.iter().zip(&types) {
            let annotation = binding.annotation.as_ref();
            self.not_generic(ty, annotation, &binding.value, once);
        }
        types.iter().for_each(|ty| self.subst.keep_mono(ty));
    }

    /// Notes for each function of a group, by their `names`, the variables
    /// that only the types of the others have ([`Notes::group_vars`]).
    fn group_vars(&mut self, names: &[Span]) {
        let ids: Vec<DefId> = (names.iter())
            .filter_map(|name| self.res.bindings.get(name).copied())
            .collect();
        let vars = |id: &DefId| self.out.def_types.get(id).map_or(&[][..], |s| &s.vars);
        let all: BTreeSet<TyVar> = ids.iter().flat_map(vars).copied().collect();
        let others: Vec<(DefId, Vec<TyVar>)> = (ids.iter())
            .map(|id| {
                (
                    *id,
                    all.iter()
                        .filter(|v| !vars(id).contains(v))
                        .copied()
                        .collect(),
                )
            })
            .collect();
        for (id, others) in others {
            if others.is_empty() {
                continue;
            }
            let undecided = |var: TyVar| match self.lacks_default(var) {
                None => Undecided::Unit,
                Some(needs) => Undecided::Needs(needs),
            };
            let others = others
                .into_iter()
                .map(|var| (var, undecided(var)))
                .collect();
            self.out.notes.group_vars.insert(id, others);
        }
    }

    /// What `var` needs to be, when `unit` is not that (D21.9).
    fn lacks_default(&self, var: TyVar) -> Option<String> {
        // A declared trait: no type is a default (T100).
        if let Some((t, _)) = self.subst.declared(var).first() {
            let name = self.res.trait_label(*t);
            return Some(format!("a type that implements `{name}`"));
        }
        let mut needs = (self.subst.traits(var).minimal()).filter(|t| !UNIT_TRAITS.contains(t));
        needs.next().map(|t| match t {
            Trait::Integer => "an integer type".to_string(),
            t => format!("a type that implements `{}`", t.name()),
        })
    }

    /// The type of `function` as its annotations give it, for the calls in
    /// its own body: with its labeled parameters, the optional ones marked,
    /// and an unknown type where nothing is written.
    fn shape(&mut self, function: &Function) -> Type {
        // The errors in the annotations come with the function itself.
        let reported = self.out.diagnostics.len();
        let mut written = |annotation: Option<&TypeExpr>, optional: bool| {
            let Some(annotation) = annotation else {
                return self.subst.fresh();
            };
            let ty = self.type_expr(annotation);
            if !optional {
                return ty;
            }
            // What a caller gives for `~port: option<int>=?`.
            match self.subst.represent(&ty) {
                Type::Con(TyCon::Option, mut args) => args.remove(0),
                _ => Type::Error,
            }
        };
        let mut params = Vec::new();
        for param in &function.params {
            params.push(match &param.kind {
                ParamKind::Positional { annotation, .. } => {
                    Param::positional(written(annotation.as_ref(), false))
                }
                ParamKind::Labeled {
                    label,
                    annotation,
                    default,
                } => {
                    let optional = matches!(default, Some(ParamDefault::Optional));
                    Param {
                        label: Some(label.text.clone()),
                        optional: default.is_some(),
                        ty: written(annotation.as_ref(), optional),
                    }
                }
            });
        }
        let ret = written(function.return_type.as_ref(), false);
        self.out.diagnostics.truncate(reported);
        Type::Fun(params, Box::new(ret))
    }

    /// Checks `pattern` against the type `ty` of the value it matches, and
    /// binds its names to the parts of `ty`.
    fn pattern(&mut self, pattern: &Pattern, ty: &Type) {
        match &pattern.kind {
            PatternKind::Wildcard => {
                self.wildcard_types.insert(pattern.span, ty.clone());
            }
            PatternKind::Var(name) => self.bind_pattern_name(name.span, ty),
            PatternKind::Unit => {
                self.expect(&Type::unit(), pattern.span, ty, None);
            }
            PatternKind::Literal(literal) => {
                let found = self.literal_pattern(literal);
                self.expect(&found, pattern.span, ty, None);
            }
            PatternKind::Range { start, end } => self.range_pattern(pattern.span, start, end, ty),
            PatternKind::Constructor { path, args } => {
                self.constructor_pattern(pattern.span, path, args.as_deref(), ty)
            }
            PatternKind::Tuple(elements) => {
                let parts: Vec<Type> = elements.iter().map(|_| self.subst.fresh()).collect();
                let tuple = Type::Tuple(parts.clone());
                if self.expect(&tuple, pattern.span, ty, None) {
                    for (element, part) in elements.iter().zip(&parts) {
                        self.pattern(element, part);
                    }
                } else {
                    for element in elements {
                        self.pattern(element, &Type::Error);
                    }
                }
            }
            PatternKind::Record(fields) => self.record_pattern(pattern.span, fields, ty),
            PatternKind::Array { elements, rest } => {
                let element = self.subst.fresh();
                let array = Type::Con(TyCon::Array, vec![element.clone()]);
                let ok = self.expect(&array, pattern.span, ty, None);
                let (element, array) = if ok {
                    (element, array)
                } else {
                    (Type::Error, Type::Error)
                };
                for e in elements {
                    self.pattern(e, &element);
                }
                if let Some(rest) = rest {
                    self.pattern(rest, &array);
                }
            }
            PatternKind::Or(alternatives) => {
                let outer = self.in_or_alternative;
                for (i, alternative) in alternatives.iter().enumerate() {
                    self.in_or_alternative = outer || i > 0;
                    self.pattern(alternative, ty);
                }
                self.in_or_alternative = outer;
            }
            PatternKind::As {
                pattern: inner,
                name,
            } => {
                self.pattern(inner, ty);
                self.bind_pattern_name(name.span, ty);
            }
        }
    }

    /// Binds a name in a pattern. In a later alternative of `|`, the name is
    /// the first alternative's, and must get the same type there.
    fn bind_pattern_name(&mut self, span: Span, ty: &Type) {
        self.name_types.insert(span, ty.clone());
        if self.in_or_alternative {
            let first = self
                .res
                .bindings
                .get(&span)
                .and_then(|id| self.out.def_types.get(id))
                .map(|scheme| scheme.ty.clone());
            if let Some(first) = first {
                let origin = Origin::new(span, "every alternative must give it one type");
                self.expect(ty, span, &first, origin);
                return;
            }
        }
        self.bind_def(span, ty.clone());
    }

    /// The type of a literal in a pattern, after checking its range.
    fn literal_pattern(&mut self, literal: &Literal) -> Type {
        match &literal.kind {
            LiteralKind::Int {
                negative,
                digits,
                suffix,
            } => {
                if let Some(error) = check_int(digits, *suffix, *negative, literal.span) {
                    self.report(error);
                }
                Type::con(int_type(*suffix))
            }
            LiteralKind::Float { digits, suffix, .. } => {
                if let Some(error) = check_float(digits, *suffix, literal.span) {
                    self.report(error);
                }
                Type::con(match suffix {
                    Some(FloatSuffix::F32) => TyCon::F32,
                    None => TyCon::Float,
                })
            }
            LiteralKind::String(_) => Type::con(TyCon::String),
            LiteralKind::Char(_) => Type::con(TyCon::Char),
            LiteralKind::Bool(_) => Type::bool(),
        }
    }

    /// `'a'..'z'` or `1..9`: two literals of one integer or char type, in
    /// order.
    fn range_pattern(&mut self, span: Span, start: &Literal, end: &Literal, ty: &Type) {
        let start_ty = self.literal_pattern(start);
        let end_ty = self.literal_pattern(end);
        let origin = Origin::new(start.span, "the range starts with this type");
        if !self.expect(&end_ty, end.span, &start_ty, origin) {
            return;
        }
        let ranged = match self.subst.shallow(&start_ty) {
            Type::Con(con, _) => con.is_integer() || con == TyCon::Char,
            _ => false,
        };
        if !ranged {
            let [found] = self.show(&[&start_ty]).try_into().expect("one");
            self.report(
                Diagnostic::error("range patterns work only on integers and chars", span)
                    .with_label(format!("this is a range of `{found}`"))
                    .with_help("match the values one by one, as in `| \"a\" | \"b\" =>`"),
            );
            return;
        }
        if let (
            Some(Pat::Ctor(Ctor::Range { lo, .. }, _)),
            Some(Pat::Ctor(Ctor::Range { hi, .. }, _)),
        ) = (lower_literal(start), lower_literal(end))
        {
            if lo > hi {
                self.report(
                    Diagnostic::error("this range is empty", span)
                        .with_label("the start is after the end")
                        .with_help("write the smaller bound first"),
                );
            }
        }
        self.expect(&start_ty, span, ty, None);
    }

    /// `None`, `Some(x)`, `Node(l, v, r)`, `Circle({radius})`.
    fn constructor_pattern(
        &mut self,
        span: Span,
        path: &Path,
        args: Option<&[Pattern]>,
        ty: &Type,
    ) {
        let unknown = |checker: &mut Self| {
            for arg in args.into_iter().flatten() {
                checker.bind_names_unknown(arg);
            }
        };
        self.note_expected_at(path, Some(ty));
        let name = path.last();
        let Some(scheme) = self
            .choose_ctor(path, Some(ty))
            .and_then(|id| self.out.def_types.get(&id))
            .cloned()
        else {
            return unknown(self);
        };
        let text = &name.text;
        let ctor_ty = self.subst.instantiate(&scheme, name.span);
        match self.subst.shallow(&ctor_ty) {
            Type::Fun(params, variant) => {
                let params: Vec<Type> = params.into_iter().map(|p| p.ty).collect();
                if !self.expect(&variant, span, ty, None) {
                    return unknown(self);
                }
                match args {
                    None => {
                        self.report(
                            Diagnostic::error(format!("`{text}` needs its payload"), span)
                                .with_label(format!("`{text}` holds a value"))
                                .with_help(format!("write `{text}(_)` to ignore it")),
                        );
                    }
                    // `Ok()` is `Ok(())` (D21.4).
                    Some([]) if params.len() == 1 => {
                        self.expect(&Type::unit(), span, &params[0], None);
                    }
                    Some(list) if list.len() != params.len() => {
                        let given = list.len();
                        let fields = params.len();
                        let plural = if fields == 1 { "value" } else { "values" };
                        self.report(
                            Diagnostic::error(
                                format!(
                                    "`{text}` holds {fields} {plural}, but the pattern has {given}"
                                ),
                                span,
                            )
                            .with_label(format!("{given} given"))
                            .with_help(
                                "write one pattern for each value, `_` for the ones to ignore",
                            ),
                        );
                        unknown(self);
                    }
                    Some(list) => {
                        for (arg, param) in list.iter().zip(&params) {
                            self.pattern(arg, param);
                        }
                    }
                }
            }
            variant => {
                self.expect(&variant, span, ty, None);
                if args.is_some() {
                    self.report(
                        Diagnostic::error(format!("`{text}` takes no payload"), span)
                            .with_label("given a payload here")
                            .with_help(format!("write `{text}` without parentheses")),
                    );
                    unknown(self);
                }
            }
        }
    }

    /// `{name, age: 18}`: the listed fields only. The type comes from the
    /// value, or else from the fields, as for record literals (§7).
    fn record_pattern(&mut self, span: Span, fields: &[FieldPattern], ty: &Type) {
        let found = match self.subst.represent(ty) {
            Type::Con(TyCon::Named(id), args) if self.is_record(id) => Some((id, args)),
            Type::Var(var) if !self.subst.is_rigid(var) => {
                let names: Vec<&Name> = fields.iter().map(|f| &f.name).collect();
                self.record_from_fields(span, &names, true).map(|id| {
                    let args = self.fresh_args(id);
                    let record = Type::Con(TyCon::Named(id), args.clone());
                    // Refused when the value needs a trait the record has not.
                    self.expect(ty, span, &record, None);
                    (id, args)
                })
            }
            Type::Error => None,
            other => {
                let [shown] = self.show(&[&other]).try_into().expect("one");
                self.report(
                    Diagnostic::error("mismatched types", span).with_label(format!(
                        "this pattern is a record, but the value is `{shown}`"
                    )),
                );
                None
            }
        };
        let Some((id, args)) = found else {
            for field in fields {
                match &field.pattern {
                    Some(p) => self.bind_names_unknown(p),
                    None => self.bind_def(field.name.span, Type::Error),
                }
            }
            return;
        };
        if self.hidden_fields(id, span) {
            for field in fields {
                match &field.pattern {
                    Some(p) => self.bind_names_unknown(p),
                    None => self.bind_def(field.name.span, Type::Error),
                }
            }
            return;
        }
        self.record_patterns.insert(span, id);
        let decl = self.out.types[&id].clone();
        let DeclBody::Record(declared) = &decl.body else {
            unreachable!("found a record type")
        };
        let map = decl.args_map(&args);
        for (i, field) in fields.iter().enumerate() {
            let text = &field.name.text;
            if let Some(first) = fields[..i].iter().find(|f| f.name.text == *text) {
                self.report(
                    Diagnostic::error(
                        format!("field `{text}` is in this pattern twice"),
                        field.name.span,
                    )
                    .with_label("named again here")
                    .with_secondary(first.name.span, "first named here")
                    .with_help(format!(
                        "name `{text}` once: `{text}: pattern as name` both looks at the value \
                         and names it"
                    )),
                );
            }
            let field_ty = match declared.iter().find(|f| f.name == *text) {
                Some(f) => {
                    let t = substitute(&f.ty, &map);
                    if f.optional {
                        Type::Con(TyCon::Option, vec![t])
                    } else {
                        t
                    }
                }
                None => {
                    let names: Vec<&str> = declared.iter().map(|f| f.name.as_str()).collect();
                    let mut diagnostic = Diagnostic::error(
                        format!("`{}` has no field `{text}`", decl.name),
                        field.name.span,
                    )
                    .with_label("unknown field");
                    if let Some(s) = closest(text, names) {
                        diagnostic = diagnostic
                            .with_fix(
                                format!("Change to `{s}`"),
                                vec![(field.name.span, s.to_string())],
                            )
                            .with_help(format!("did you mean `{s}`?"));
                    }
                    self.report(diagnostic);
                    Type::Error
                }
            };
            match &field.pattern {
                Some(p) => self.pattern(p, &field_ty),
                None => self.bind_pattern_name(field.name.span, &field_ty),
            }
        }
    }

    // Exhaustiveness.

    /// `pattern` for the exhaustiveness check, or `None` when part of it
    /// cannot be checked yet (a constructor in a module) or has an error.
    fn lower(&self, pattern: &Pattern) -> Option<Pat> {
        Some(match &pattern.kind {
            PatternKind::Wildcard | PatternKind::Var(_) => Pat::Wild,
            PatternKind::As { pattern, .. } => self.lower(pattern)?,
            PatternKind::Unit => Pat::Ctor(Ctor::Unit, Vec::new()),
            PatternKind::Literal(literal) => lower_literal(literal)?,
            PatternKind::Range { start, end } => {
                match (lower_literal(start)?, lower_literal(end)?) {
                    (
                        Pat::Ctor(Ctor::Range { lo, domain, .. }, _),
                        Pat::Ctor(Ctor::Range { hi, .. }, _),
                    ) => Pat::Ctor(Ctor::Range { lo, hi, domain }, Vec::new()),
                    _ => return None,
                }
            }
            PatternKind::Tuple(elements) => {
                let args = elements
                    .iter()
                    .map(|e| self.lower(e))
                    .collect::<Option<Vec<_>>>()?;
                Pat::Ctor(Ctor::Tuple(args.len()), args)
            }
            PatternKind::Record(fields) => {
                let id = self.record_patterns.get(&pattern.span)?;
                let DeclBody::Record(declared) = &self.out.types.get(id)?.body else {
                    return None;
                };
                let mut args = Vec::new();
                for decl_field in declared {
                    let listed = fields.iter().find(|f| f.name.text == decl_field.name);
                    args.push(match listed.and_then(|f| f.pattern.as_ref()) {
                        Some(p) => self.lower(p)?,
                        None => Pat::Wild,
                    });
                }
                let names = declared.iter().map(|f| f.name.clone()).collect();
                Pat::Ctor(Ctor::Record(std::rc::Rc::new(names)), args)
            }
            PatternKind::Array { elements, rest } => {
                let args = elements
                    .iter()
                    .map(|e| self.lower(e))
                    .collect::<Option<Vec<_>>>()?;
                match rest {
                    None => Pat::Ctor(
                        Ctor::Array {
                            len: args.len(),
                            open: false,
                        },
                        args,
                    ),
                    Some(_) => Pat::ArrayRest(args),
                }
            }
            PatternKind::Or(alternatives) => Pat::Or(
                alternatives
                    .iter()
                    .map(|a| self.lower(a))
                    .collect::<Option<Vec<_>>>()?,
            ),
            PatternKind::Constructor { path, args } => {
                let span = path.last().span;
                let id = (self.out.ctor_uses.get(&span)).or_else(|| self.res.uses.get(&span))?;
                let (index, all) = self.variant_family(*id)?;
                let arity = all[index].1;
                let args = match args {
                    Some(list) if list.len() == arity => list
                        .iter()
                        .map(|a| self.lower(a))
                        .collect::<Option<Vec<_>>>()?,
                    _ => vec![Pat::Wild; arity],
                };
                Pat::Ctor(Ctor::Variant { index, all }, args)
            }
        })
    }

    /// The case index of constructor `id`, and every case of its variant
    /// with its number of payload patterns.
    #[allow(clippy::type_complexity)]
    fn variant_family(&self, id: DefId) -> Option<(usize, std::rc::Rc<Vec<(String, usize)>>)> {
        if let Some((type_id, index)) = self.ctor_of.get(&id) {
            let DeclBody::Variant(ctors) = &self.out.types.get(type_id)?.body else {
                return None;
            };
            let all = ctors
                .iter()
                .map(|c| {
                    let arity = match &c.payload {
                        CtorPayload::None => 0,
                        CtorPayload::Tuple(types) => types.len(),
                        CtorPayload::Record => 1,
                    };
                    (c.name.clone(), arity)
                })
                .collect();
            return Some((*index, std::rc::Rc::new(all)));
        }
        let def = self.res.def(id);
        if def.span.is_some() {
            return None;
        }
        let (all, index): (&[(&str, usize)], usize) = match def.name.as_str() {
            "None" => (&[("None", 0), ("Some", 1)], 0),
            "Some" => (&[("None", 0), ("Some", 1)], 1),
            "Ok" => (&[("Ok", 1), ("Error", 1)], 0),
            "Error" => (&[("Ok", 1), ("Error", 1)], 1),
            _ => return None,
        };
        let all = all.iter().map(|(n, a)| (n.to_string(), *a)).collect();
        Some((index, std::rc::Rc::new(all)))
    }

    /// Up to three values no row matches, as source.
    fn missing_cases(&self, mut rows: Vec<Vec<Pat>>) -> Vec<String> {
        let mut missing = Vec::new();
        while missing.len() < 3 {
            let Some(witness) = exhaustive::useful(&rows, &[Pat::Wild]) else {
                break;
            };
            let shown = format!("`{}`", exhaustive::show(&witness[0]));
            if missing.contains(&shown) {
                break;
            }
            let everything_else = shown == "`_`";
            missing.push(shown);
            // `_` already says "everything else".
            if everything_else {
                break;
            }
            rows.push(witness.iter().map(exhaustive::widen).collect());
        }
        missing
    }

    /// For a `let` or a parameter: the cases `pattern` does not match.
    fn refutable(&self, pattern: &Pattern) -> Vec<String> {
        match self.lower(pattern) {
            Some(pat) => self.missing_cases(vec![vec![pat]]),
            None => Vec::new(),
        }
    }

    /// Checks that a `let` pattern always matches, or that its `else` can
    /// run.
    fn check_let_pattern(&mut self, binding: &Let) {
        let missing = self.refutable(&binding.pattern);
        match (&binding.else_block, missing.is_empty()) {
            (None, false) => {
                let list = and_list(&missing);
                let verb = if missing.len() == 1 { "is" } else { "are" };
                self.report(
                    Diagnostic::error("this pattern might not match", binding.pattern.span)
                        .with_label(format!("{list} {verb} not handled"))
                        .with_help(
                            "handle the other cases with `let ... else { ... }`, or use a `switch`",
                        ),
                );
            }
            (Some(else_block), true) => {
                self.report(
                    Diagnostic::warning(
                        "this pattern always matches, so the `else` block never runs",
                        binding.pattern.span,
                    )
                    .with_label("matches every value")
                    .with_secondary(else_block.span, "never runs")
                    .with_help("remove the `else` block"),
                );
            }
            _ => {}
        }
    }

    fn check_param_pattern(&mut self, pattern: &Pattern) {
        let missing = self.refutable(pattern);
        if !missing.is_empty() {
            let list = and_list(&missing);
            let verb = if missing.len() == 1 { "is" } else { "are" };
            self.report(
                Diagnostic::error("this parameter pattern might not match", pattern.span)
                    .with_label(format!("{list} {verb} not handled"))
                    .with_help("take the value as a name, and match it with `switch` in the body"),
            );
        }
    }

    /// A `switch`: the arms' patterns against the value, guards as `bool`,
    /// and bodies of one type; then exhaustiveness (guards do not count) and
    /// unreachable arms.
    fn switch(&mut self, value: &Expr, arms: &[Arm], hint: Option<Type>) -> Type {
        let value_ty = self.expr(value);
        self.arms(value, &value_ty, arms, None, hint)
    }

    /// The arms of a `switch` over `value`, or of the `catch` for the error
    /// in it: `value_ty` is what they match. `ok` is the type a `catch`
    /// already has, and where from.
    fn arms(
        &mut self,
        value: &Expr,
        value_ty: &Type,
        arms: &[Arm],
        ok: Option<(Type, Span)>,
        hint: Option<Type>,
    ) -> Type {
        let catch = ok.is_some();
        let sets_type = if catch {
            "the `Ok` value here sets the type of each case"
        } else {
            "the first case sets the type of the `switch`"
        };
        let mut pattern_errors = false;
        let mut result: Option<(Type, Span)> = ok;
        for arm in arms {
            let errors = self.errors();
            self.pattern(&arm.pattern, value_ty);
            pattern_errors |= self.errors() != errors;
            if let Some(guard) = &arm.guard {
                let ty = self.expr(guard);
                let origin = Origin::new(guard.span, "a guard is a condition");
                self.expect(&ty, guard.span, &Type::bool(), origin);
            }
            let ty = self.maybe_hinted(&arm.body, hint.as_ref());
            let body_span = last_value_span(&arm.body);
            match &result {
                None => result = Some((ty, body_span)),
                Some((first, first_span)) => {
                    let origin = Origin::new(*first_span, sets_type);
                    let first = first.clone();
                    self.expect(&ty, body_span, &first, origin);
                }
            }
        }
        let unknown = catch && matches!(self.subst.shallow(value_ty), Type::Error);
        if !pattern_errors && !unknown {
            self.check_arms(value, value_ty, arms, catch);
            self.keep_wildcards(arms);
        }
        match result {
            Some((ty, _)) => ty,
            None => self.subst.fresh(),
        }
    }

    fn check_arms(&mut self, value: &Expr, value_ty: &Type, arms: &[Arm], catch: bool) {
        let Some(patterns) = arms
            .iter()
            .map(|arm| self.lower(&arm.pattern))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let mut rows: Vec<Vec<Pat>> = Vec::new();
        for (arm, pat) in arms.iter().zip(patterns) {
            if exhaustive::useful(&rows, std::slice::from_ref(&pat)).is_none() {
                self.report(
                    Diagnostic::warning("unreachable case", arm.pattern.span)
                        .with_label("the cases above already match every value this matches")
                        .with_help("remove it, or move it above the cases that cover it"),
                );
            }
            if arm.guard.is_none() {
                rows.push(vec![pat]);
            }
        }
        let mut missing = self.missing_cases(rows);
        if !missing.is_empty() {
            self.name_shared_types(value_ty, &mut missing);
            let plural = if missing.len() == 1 { "case" } else { "cases" };
            let (word, what) = if catch {
                ("catch", "error")
            } else {
                ("switch", "case")
            };
            self.report(
                Diagnostic::error(format!("`{word}` does not handle every {what}"), value.span)
                    .with_label(format!("missing {plural}: {}", and_list(&missing)))
                    .with_help("add a case for each, or `| _ => ...` for everything else"),
            );
        }
    }

    fn bind_names_unknown(&mut self, pattern: &Pattern) {
        let mut names = Vec::new();
        names_in(pattern, &mut names);
        for span in names {
            self.bind_def(span, Type::Error);
        }
    }

    /// The type of a value used by a form typed in a later task.
    fn unknown(&mut self, ty: &Type) -> Type {
        self.subst.poison(ty);
        Type::Error
    }

    // Type declarations.

    /// Declares the types of a `type` item. In a `type rec`, the
    /// definitions can use each other, so all of them are registered before
    /// any body is read; aliases are expanded in dependency order, and an
    /// alias that expands into itself is an error.
    fn type_item(&mut self, type_item: &TypeItem, item_decorators: &[Decorator]) {
        let ids = self.register_types(type_item, item_decorators);
        self.alias_bodies(type_item.opaque, &ids);
        self.pending = ids
            .iter()
            .filter(|(_, def)| !matches!(def.body, TypeBody::Alias(_)))
            .map(|(id, def)| (*id, (*def).clone()))
            .collect();
        for (id, _) in &ids {
            self.declare_body(*id, None);
        }
        self.mark_types();
    }

    /// Works out which traits the types declared so far lack.
    fn mark_types(&mut self) {
        self.derived_bodies = false;
        self.mark_incomparable();
        self.mark_no_eq();
        self.marked = self.declared_types.len();
        self.mark_lacks();
        self.mark_conditional();
    }

    /// Registers the types of a `type` item without what they are made of,
    /// and gives them.
    fn register_types<'d>(
        &mut self,
        type_item: &'d TypeItem,
        item_decorators: &'d [Decorator],
    ) -> Vec<(DefId, &'d TypeDef)> {
        let mut ids = Vec::new();
        // Each type of a `type rec` has its own decorators (R25, D368).
        for (def, decorators) in type_item.each(item_decorators) {
            let (no_show, no_eq) = type_opt_outs(decorators);
            let no_wildcard = has_bare(decorators, "noWildcard");
            let Some(id) = self.res.bindings.get(&def.name.span).copied() else {
                continue;
            };
            let mut params = Vec::new();
            for param in &def.params {
                let var = self.subst.fresh();
                let Type::Var(tv) = var else { unreachable!() };
                self.generic.insert(tv);
                if let Some(param_id) = self.res.bindings.get(&param.span) {
                    self.type_vars.insert(*param_id, var);
                    self.param_defs.insert(tv, *param_id);
                }
                params.push(tv);
            }
            // Records and variants are nominal, so their bodies are not
            // needed to use their names; an alias gets its body below.
            let body = match def.body {
                TypeBody::Alias(_) => DeclBody::Alias(Type::Error),
                TypeBody::Record(_) => DeclBody::Record(Vec::new()),
                TypeBody::Variant(_) => DeclBody::Variant(Vec::new()),
            };
            let name = def.name.text.clone();
            let opaque = type_item.opaque;
            // A transparent alias is expanded away, so the attribute would
            // have nothing of its own to hide or to make incomparable.
            let alias = matches!(def.body, TypeBody::Alias(_)) && !opaque;
            if alias && (no_show || no_eq) {
                self.reject_alias_opt_out(decorators, def);
            }
            let variant = matches!(def.body, TypeBody::Variant(_));
            if no_wildcard && !variant {
                self.reject_no_wildcard(decorators, def);
            }
            let decl = TypeDecl {
                name,
                params,
                body,
                opaque,
                no_show: no_show && !alias,
                no_eq: no_eq && !alias,
                no_wildcard: no_wildcard && variant,
            };
            self.out.types.insert(id, decl);
            self.declared_types.push(id);
            ids.push((id, def));
        }
        ids
    }

    /// Reads what the aliases of a `type` item stand for.
    fn alias_bodies(&mut self, opaque: bool, ids: &[(DefId, &TypeDef)]) {
        for (id, def) in self.alias_order(ids) {
            if let TypeBody::Alias(ty) = &def.body {
                let body = self.type_expr(ty);
                if opaque {
                    let params = self.out.types[&id].params.clone();
                    let entry = (params, body.clone());
                    self.subst.transparent.insert(TyCon::Named(id), entry);
                }
                self.set_body(id, DeclBody::Alias(body));
            }
        }
    }

    /// Finds the types whose structural traits depend on an `impl` that is
    /// not for every type ([`Subst::conditional`]).
    fn mark_conditional(&mut self) {
        let for_some = |scheme: &Scheme| match &scheme.ty {
            Type::Con(_, args) => {
                let variables: HashSet<&Type> = (args.iter())
                    .filter(|arg| matches!(arg, Type::Var(_)))
                    .collect();
                !scheme.bounds.is_empty()
                    || !scheme.declared.is_empty()
                    || variables.len() < args.len()
            }
            _ => true,
        };
        let impls: HashSet<DefId> = (self.subst.builtin_impls.iter())
            .filter(|(t, scheme)| t.structural() && for_some(scheme))
            .filter_map(|(_, scheme)| match &scheme.ty {
                Type::Con(TyCon::Named(id), _) => Some(*id),
                _ => None,
            })
            .collect();
        // As in [`Checker::mark_lacks`], the types decided before stay as
        // they are, unless an `impl` came since: a type holds only types
        // declared before it or with it.
        let count = self.subst.builtin_impls.len();
        if count != self.conditional_impls || impls.is_empty() {
            self.conditional_seen.clear();
            self.subst.conditional.clear();
            self.conditional_impls = count;
        }
        // The common case: every `impl` is for a whole type.
        if impls.is_empty() {
            return;
        }
        let mut fresh: HashMap<DefId, Held> = HashMap::new();
        for (id, decl) in &self.out.types {
            if self.conditional_seen.insert(*id) {
                let held = Held {
                    params: decl.params.clone(),
                    types: decl.holds(),
                    no_show: decl.no_show,
                };
                fresh.insert(*id, held);
            }
        }
        // From each type found to those that hold it.
        let mut holders: HashMap<DefId, Vec<DefId>> = HashMap::new();
        let mut next: Vec<DefId> = Vec::new();
        for (id, held) in &fresh {
            let mut names = Vec::new();
            held.types.iter().for_each(|ty| declared_in(ty, &mut names));
            let known = |id: &DefId| impls.contains(id) || self.subst.conditional.contains_key(id);
            if impls.contains(id) || names.iter().any(known) {
                next.push(*id);
            }
            for name in names {
                holders.entry(name).or_default().push(*id);
            }
        }
        while let Some(id) = next.pop() {
            if let Some(held) = fresh.remove(&id) {
                self.subst.conditional.insert(id, held);
                next.extend(holders.remove(&id).unwrap_or_default());
            }
        }
    }

    /// Which structural `Eq`, `Ord` and `Hash` each declared type lacks
    /// ([`Subst::lacks`]): a function or `@noEq` takes all three, and a
    /// field takes what its type lacks. A held type with an `impl` has that
    /// trait whatever its fields are, and one with its own `Eq` has no
    /// structural `Ord` or `Hash` (D78). Done again once the `impl`s of a
    /// list of items are known.
    fn mark_lacks(&mut self) {
        let all = Traits::of(&[Trait::Eq, Trait::Ord, Trait::Hash]);
        // Without a type that holds a function, a `@noEq` type, or an
        // `impl` of Eq, Ord or Hash, every type has all three: the common
        // case, decided without going through every type again.
        let comparing_impls = (self.subst.builtin_impls.iter())
            .filter(|(t, _)| matches!(t, Trait::Eq | Trait::Ord | Trait::Hash))
            .count();
        if self.subst.incomparable.is_empty() && self.subst.no_eq.is_empty() && comparing_impls == 0
        {
            self.subst.lacks.clear();
            self.lacks_from = 0;
            return;
        }
        // The types decided before keep what they lack, unless an `impl`
        // came since.
        if comparing_impls != self.lacks_impls {
            self.lacks_from = 0;
            self.subst.lacks.clear();
            self.lacks_impls = comparing_impls;
        }
        let fresh: Vec<DefId> = (self.declared_types[self.lacks_from..].iter())
            // One declared early is taken back until its own turn comes.
            .filter(|id| self.out.types.contains_key(*id))
            .copied()
            .collect();
        self.lacks_from = self.declared_types.len();
        let mut lacks: HashMap<DefId, Traits> = std::mem::take(&mut self.subst.lacks);
        for id in &fresh {
            if self.out.types[id].no_eq {
                lacks.insert(*id, all);
            }
        }
        let mut impls: HashMap<(Trait, DefId), Vec<&Type>> = HashMap::new();
        for (t, scheme) in &self.subst.builtin_impls {
            if let Type::Con(TyCon::Named(id), _) = &scheme.ty {
                impls.entry((*t, *id)).or_default().push(&scheme.ty);
            }
        }
        let impl_for = |t: Trait, id: DefId, ty: &Type| {
            let heads = impls.get(&(t, id)).map_or(&[][..], |heads| heads);
            if (heads.iter()).any(|head| covers(head, ty, &mut HashMap::new())) {
                ImplFor::All
            } else if heads.iter().any(|head| overlap([(*head, ty)])) {
                ImplFor::Some
            } else {
                ImplFor::None
            }
        };
        loop {
            let mut changed = false;
            for id in &fresh {
                let decl = &self.out.types[id];
                let mut found = lacks.get(id).copied().unwrap_or_default();
                let add = |ty: &Type, found: &mut Traits| {
                    *found = found.union(type_lacks(ty, &lacks, &impl_for));
                };
                match &decl.body {
                    DeclBody::Alias(ty) => add(ty, &mut found),
                    DeclBody::Record(fields) => {
                        for field in fields {
                            add(&field.ty, &mut found);
                        }
                    }
                    DeclBody::Variant(ctors) => {
                        for ctor in ctors {
                            match &ctor.payload {
                                CtorPayload::Tuple(types) => {
                                    for ty in types {
                                        add(ty, &mut found);
                                    }
                                }
                                CtorPayload::Record => {
                                    found = found
                                        .union(lacks.get(&ctor.id).copied().unwrap_or_default());
                                }
                                CtorPayload::None => {}
                            }
                        }
                    }
                }
                let found = found.without(Traits::of(&[Trait::Show]));
                if !found.is_empty() && lacks.get(id) != Some(&found) {
                    lacks.insert(*id, found);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        self.subst.lacks = lacks;
    }

    /// `@noShow` or `@noEq` on a transparent alias: the name is not a type
    /// of its own, so neither attribute can stick to it (T102).
    fn reject_alias_opt_out(&mut self, decorators: &[Decorator], def: &TypeDef) {
        for decorator in decorators {
            let Some(name) = single_decorator(decorator) else {
                continue;
            };
            if decorator.args.is_some() || (name != "noShow" && name != "noEq") {
                continue;
            }
            let text = def.name.text.clone();
            self.report(
                Diagnostic::error(format!("`@{name}` needs a type of its own"), decorator.span)
                    .with_label(format!("`{text}` is another name for a type"))
                    .with_help(format!(
                        "use a record, a variant, or `opaque type {text} = ...`"
                    )),
            );
        }
    }

    /// `@noWildcard` on a record or an alias: only a variant has
    /// constructors for a `switch` to name (D267 (v)).
    fn reject_no_wildcard(&mut self, decorators: &[Decorator], def: &TypeDef) {
        let text = def.name.text.clone();
        let (label, help) = match def.body {
            TypeBody::Record(_) => (
                format!("`{text}` is a record"),
                "a record is matched by its fields: put `@noWildcard` on the variant types \
                 they hold"
                    .to_string(),
            ),
            _ => (
                format!("`{text}` is another name for a type"),
                "put `@noWildcard` on the variant this name stands for".to_string(),
            ),
        };
        for decorator in decorators {
            if decorator.args.is_none() && single_decorator(decorator) == Some("noWildcard") {
                self.report(
                    Diagnostic::error("`@noWildcard` belongs on a variant type", decorator.span)
                        .with_label(label.clone())
                        .with_help(help.clone()),
                );
            }
        }
    }

    /// Finds the declared types that hold a function, directly or through
    /// other declared types, so that Eq, Ord and Hash reject them as they
    /// reject functions (§8). Repeats until no new type is found, because a
    /// type may hold one declared later.
    fn mark_incomparable(&mut self) {
        let mut known = std::mem::take(&mut self.subst.incomparable);
        self.spread(&mut known, |_| false, holds_function);
        self.subst.incomparable = known;
    }

    /// Types with `@noEq`, and every declared type that holds one, so Eq,
    /// Ord and Hash reject them the way they reject a function (T102).
    fn mark_no_eq(&mut self) {
        let mut known = std::mem::take(&mut self.subst.no_eq);
        self.spread(&mut known, |decl| decl.no_eq, holds_no_eq);
        self.subst.no_eq = known;
    }

    /// Adds to `known` the types for which `own` says so, and those that
    /// hold a type for which `holds` does. Only the types that came since
    /// the last time are looked at, unless one of them is found: then a
    /// type before it may hold it.
    fn spread(
        &self,
        known: &mut HashSet<DefId>,
        own: impl Fn(&TypeDecl) -> bool,
        holds: impl Fn(&Type, &HashSet<DefId>) -> bool,
    ) {
        let mut among = &self.declared_types[self.marked..];
        loop {
            let found: Vec<DefId> = among
                .iter()
                .filter(|id| !known.contains(id))
                .filter(|id| {
                    let Some(decl) = self.out.types.get(*id) else {
                        return false;
                    };
                    own(decl)
                        || match &decl.body {
                            DeclBody::Alias(ty) => holds(ty, known),
                            DeclBody::Record(fields) => {
                                fields.iter().any(|field| holds(&field.ty, known))
                            }
                            DeclBody::Variant(ctors) => {
                                ctors.iter().any(|ctor| match &ctor.payload {
                                    CtorPayload::None => false,
                                    CtorPayload::Tuple(types) => {
                                        types.iter().any(|ty| holds(ty, known))
                                    }
                                    CtorPayload::Record => known.contains(&ctor.id),
                                })
                            }
                        }
                })
                .copied()
                .collect();
            if found.is_empty() {
                return;
            }
            known.extend(found);
            among = &self.declared_types;
        }
    }

    /// Whether `ty` is a declared type that `@noEq` removed Eq, Ord and
    /// Hash from, itself or through a type it holds.
    fn named_no_eq(&self, ty: &Type) -> bool {
        matches!(ty, Type::Con(TyCon::Named(id), _) if self.subst.no_eq.contains(id))
    }

    /// Why `ty` cannot be compared or hashed, and the `impl` that would
    /// give `missing` back (T102).
    fn no_eq_help(&mut self, ty: &Type, missing: Trait) -> Option<String> {
        let Type::Con(TyCon::Named(id), _) = ty else {
            return None;
        };
        let [name] = self.show(&[ty]).try_into().expect("one");
        let trait_name = missing.name();
        let own = self.out.types.get(id).is_some_and(|decl| decl.no_eq);
        let why = if own {
            format!("`{name}` has `@noEq`, so it cannot be compared or hashed")
        } else if let Some(cause) = self.no_eq_cause(ty, &mut HashSet::new()) {
            let [inner] = self.show(&[&cause]).try_into().expect("one");
            format!(
                "`{name}` holds `{inner}`, which has `@noEq`, so it cannot be compared or hashed"
            )
        } else {
            format!("`{name}` has `@noEq`, so it cannot be compared or hashed")
        };
        Some(format!(
            "{why}; write `impl {trait_name} for {name} = {{ ... }}` to compare it another way"
        ))
    }

    /// The `@noEq` type inside `ty`, if `ty` is not one itself.
    fn no_eq_cause(&self, ty: &Type, seen: &mut HashSet<DefId>) -> Option<Type> {
        match ty {
            Type::Con(TyCon::Named(id), args) => {
                let id = *id;
                if self.out.types.get(&id).is_some_and(|decl| decl.no_eq) {
                    return Some(ty.clone());
                }
                if let Some(found) = args.iter().find_map(|arg| self.no_eq_cause(arg, seen)) {
                    return Some(found);
                }
                if !seen.insert(id) {
                    return None;
                }
                let body = self.out.types.get(&id)?.body.clone();
                match body {
                    DeclBody::Alias(inner) => self.no_eq_cause(&inner, seen),
                    DeclBody::Record(fields) => fields
                        .iter()
                        .find_map(|field| self.no_eq_cause(&field.ty, seen)),
                    DeclBody::Variant(ctors) => ctors.iter().find_map(|ctor| match &ctor.payload {
                        CtorPayload::None => None,
                        CtorPayload::Tuple(types) => {
                            types.iter().find_map(|ty| self.no_eq_cause(ty, seen))
                        }
                        CtorPayload::Record => {
                            self.no_eq_cause(&Type::Con(TyCon::Named(ctor.id), Vec::new()), seen)
                        }
                    }),
                }
            }
            Type::Con(_, args) | Type::Tuple(args) => {
                args.iter().find_map(|arg| self.no_eq_cause(arg, seen))
            }
            _ => None,
        }
    }

    /// Reads the body of the record or variant `id` if it is still
    /// pending; `spread` is the type spread that needs it first.
    fn declare_body(&mut self, id: DefId, spread: Option<Span>) {
        let Some(def) = self.pending.remove(&id) else {
            return;
        };
        self.visiting.push((id, spread));
        match &def.body {
            TypeBody::Alias(_) => {}
            TypeBody::Record(entries) => {
                let fields = self.field_types(entries);
                // The fields of `Fields.field` and `Constructors.constructor`
                // are read only from the `f` and `c` of a derive, whose type
                // is known, so `x.name` elsewhere never finds them.
                let file = self.res.def(id).file;
                let derive_only = self.res.stdlib_files.contains(&file)
                    && matches!(
                        self.res.file_modules.get(file as usize).map(String::as_str),
                        Some("Fields" | "Constructors")
                    );
                for field in fields.iter().filter(|_| !derive_only) {
                    self.fields.entry(field.name.clone()).or_default().push(id);
                }
                self.set_body(id, DeclBody::Record(fields));
            }
            TypeBody::Variant(constructors) => {
                let ctors = self.constructors(id, constructors);
                self.set_body(id, DeclBody::Variant(ctors));
            }
        }
        self.visiting.pop();
    }

    fn set_body(&mut self, id: DefId, body: DeclBody) {
        if let Some(decl) = self.out.types.get_mut(&id) {
            decl.body = body;
            self.declared_types.push(id);
            self.derived_bodies = true;
        }
        self.unmark(id);
    }

    /// Forgets which traits the type `id` lacks, for [`Checker::mark_types`]
    /// to work it out again: it was decided from another body.
    fn unmark(&mut self, id: DefId) {
        self.subst.lacks.remove(&id);
        self.conditional_seen.remove(&id);
        self.subst.conditional.remove(&id);
        self.subst.incomparable.remove(&id);
        self.subst.no_eq.remove(&id);
    }

    /// The aliases of a group in an order where each comes after the
    /// aliases it uses. An alias that uses itself, directly or through
    /// others, is reported and left as `Error`.
    fn alias_order<'d>(&mut self, group: &[(DefId, &'d TypeDef)]) -> Vec<(DefId, &'d TypeDef)> {
        let aliases: HashMap<DefId, &TypeDef> = group
            .iter()
            .filter(|(_, def)| matches!(def.body, TypeBody::Alias(_)))
            .map(|(id, def)| (*id, *def))
            .collect();
        let mut order = Vec::new();
        let mut state: HashMap<DefId, bool> = HashMap::new(); // false: visiting
        for (id, _) in group {
            if aliases.contains_key(id) {
                self.visit_alias(*id, &aliases, &mut state, &mut order);
            }
        }
        order
    }

    fn visit_alias<'d>(
        &mut self,
        id: DefId,
        aliases: &HashMap<DefId, &'d TypeDef>,
        state: &mut HashMap<DefId, bool>,
        order: &mut Vec<(DefId, &'d TypeDef)>,
    ) -> bool {
        match state.get(&id) {
            Some(true) => return true,
            Some(false) => return false,
            None => {}
        }
        state.insert(id, false);
        let def = aliases[&id];
        let TypeBody::Alias(ty) = &def.body else {
            unreachable!()
        };
        let mut uses = Vec::new();
        named_in(ty, &mut uses);
        for span in uses {
            let Some(used) = self.res.uses.get(&span).copied() else {
                continue;
            };
            if aliases.contains_key(&used) && !self.visit_alias(used, aliases, state, order) {
                let name = &def.name.text;
                self.report(
                    Diagnostic::error(format!("type alias `{name}` expands into itself"), span)
                        .with_label(format!(
                            "using `{}` here never ends",
                            self.res.def(used).name
                        ))
                        .with_secondary(def.name.span, "an alias is replaced by its definition")
                        .with_help(format!(
                            "use a variant, which can be recursive: \
                             `type rec {name} = {}(...)`",
                            capitalize(name)
                        )),
                );
                // Left as `Error`, and not visited again.
                state.insert(id, true);
                return true;
            }
        }
        state.insert(id, true);
        order.push((id, def));
        true
    }

    /// The fields of a record type, with those of each type spread in its
    /// place (D28). A field may appear only once.
    fn field_types(&mut self, entries: &[RecordEntry]) -> Vec<FieldType> {
        // Where each field came from: its name, or the spread that copied it.
        let mut seen: HashMap<String, (Span, bool)> = HashMap::new();
        let mut out = Vec::new();
        for entry in entries {
            let (fields, at, spread) = match entry {
                RecordEntry::Field(field) => {
                    let ty = self.type_expr(&field.ty);
                    let field = FieldType {
                        name: field.name.text.clone(),
                        span: field.name.span,
                        mutable: field.mutable,
                        optional: field.optional,
                        ty,
                        attributes: field.decorators.clone(),
                    };
                    let at = field.span;
                    (vec![field], at, false)
                }
                RecordEntry::Spread(spread) => match self.spread_fields(spread) {
                    Some(fields) => (fields, spread.span, true),
                    None => continue,
                },
            };
            // The fields declared before, with where each first came from.
            let mut twice: Vec<(String, Span, bool)> = Vec::new();
            for field in fields {
                if let Some(&(first, first_spread)) = seen.get(&field.name) {
                    twice.push((field.name, first, first_spread));
                    continue;
                }
                seen.insert(field.name.clone(), (at, spread));
                out.push(field);
            }
            if let Some((name, first, first_spread)) = twice.first().cloned() {
                let names: Vec<String> = twice.iter().map(|(n, ..)| format!("`{n}`")).collect();
                let message = match names.as_slice() {
                    [one] => format!("field {one} is declared twice"),
                    _ => format!("fields {} are declared twice", and_list(&names)),
                };
                let label = if spread {
                    format!("this spread brings {} again", and_list(&names))
                } else {
                    "declared again here".to_string()
                };
                let secondary = if first_spread && twice.len() > 1 {
                    "they first come from this spread".to_string()
                } else if first_spread {
                    format!("`{name}` comes from this spread")
                } else {
                    "first declared here".to_string()
                };
                let help = if spread || first_spread {
                    "a field can appear only once, and a spread never replaces one; \
                     rename the field, or list the fields you need instead of spreading"
                } else {
                    "rename or remove one of them"
                };
                self.report(
                    Diagnostic::error(message, at)
                        .with_label(label)
                        .with_secondary(first, secondary)
                        .with_help(help),
                );
            }
        }
        out
    }

    /// The fields that `...source` copies, or `None` after an error.
    fn spread_fields(&mut self, spread: &TypeSpread) -> Option<Vec<FieldType>> {
        let mut ty = self.type_expr(&spread.ty);
        loop {
            let (id, args) = match self.subst.shallow(&ty) {
                Type::Error => return None,
                Type::Con(TyCon::Named(id), args) if self.out.types.contains_key(&id) => (id, args),
                other => {
                    let label = match &spread.ty.kind {
                        TypeExprKind::Var(name) => {
                            format!("`{}` is a type variable, not a record type", name.text)
                        }
                        _ => {
                            let [shown] = self.show(&[&other]).try_into().expect("one");
                            format!("`{shown}` is not a record type")
                        }
                    };
                    self.not_spreadable(spread, &label);
                    return None;
                }
            };
            if self.visiting.iter().any(|(v, _)| *v == id) {
                self.spread_cycle(id, spread.span);
                return None;
            }
            self.declare_body(id, Some(spread.span));
            let decl = self.out.types[&id].clone();
            let def = self.res.def(id);
            if decl.opaque && !self.sees_inside(def.file) {
                let [shown] = self
                    .show(&[&Type::Con(TyCon::Named(id), Vec::new())])
                    .try_into()
                    .expect("one");
                let file = &self.res.file_names[def.file as usize];
                self.report(
                    Diagnostic::error(format!("cannot spread the opaque type `{shown}`"), spread.span)
                        .with_label("its fields are private")
                        .with_help(format!(
                            "only `{file}` can see the fields of `{shown}`; list the fields you need instead"
                        )),
                );
                return None;
            }
            let map = decl.args_map(&args);
            match &decl.body {
                DeclBody::Record(fields) => {
                    let fields = fields
                        .iter()
                        .map(|f| FieldType {
                            ty: substitute(&f.ty, &map),
                            ..f.clone()
                        })
                        .collect();
                    return Some(fields);
                }
                // An opaque alias in its own file stands for its body.
                DeclBody::Alias(body) => ty = substitute(body, &map),
                DeclBody::Variant(_) => {
                    let name = &decl.name;
                    self.not_spreadable(spread, &format!("`{name}` is a variant"));
                    return None;
                }
            }
        }
    }

    fn not_spreadable(&mut self, spread: &TypeSpread, label: &str) {
        self.report(
            Diagnostic::error("only record types can be spread", spread.span)
                .with_label(label)
                .with_help("a type spread copies the fields of a record type into this one"),
        );
    }

    /// Reports the spread at `span`, which needs the fields of `id` while
    /// they are being read.
    fn spread_cycle(&mut self, id: DefId, span: Span) {
        let start = self
            .visiting
            .iter()
            .position(|(v, _)| *v == id)
            .expect("visiting");
        let chain: Vec<(DefId, Option<Span>)> = self.visiting[start..].to_vec();
        let names: Vec<String> = chain
            .iter()
            .map(|(v, _)| format!("`{}`", self.res.def(*v).name))
            .collect();
        let (message, label, help) = match names.as_slice() {
            [one] => (
                format!("type {one} spreads itself"),
                format!("copies the fields of {one} into {one}"),
                "a record cannot include its own fields; remove this spread",
            ),
            _ => (
                format!("types {} spread each other", and_list(&names)),
                "this spread closes the cycle".to_string(),
                "a record cannot include its own fields; remove one of the spreads",
            ),
        };
        let mut diagnostic = Diagnostic::error(message, span)
            .with_label(label)
            .with_help(help);
        for (v, at) in chain.iter().skip(1) {
            if let Some(at) = at {
                let name = self.res.def(*v).name.clone();
                diagnostic =
                    diagnostic.with_secondary(*at, format!("needs the fields of `{name}`"));
            }
        }
        self.report(diagnostic);
    }

    /// The constructors of the variant `type_id`, each with its scheme.
    fn constructors(&mut self, type_id: DefId, constructors: &[ConstructorDecl]) -> Vec<CtorType> {
        let params = self.out.types[&type_id].params.clone();
        let args: Vec<Type> = params.iter().map(|v| Type::Var(*v)).collect();
        let variant = Type::Con(TyCon::Named(type_id), args.clone());
        let mut out = Vec::new();
        for constructor in constructors {
            let Some(id) = self.res.bindings.get(&constructor.name.span).copied() else {
                continue;
            };
            let (payload, ty) = match &constructor.payload {
                None => (CtorPayload::None, variant.clone()),
                Some(Payload::Tuple(types)) => {
                    let types: Vec<Type> = types.iter().map(|t| self.type_expr(t)).collect();
                    let params = types.iter().cloned().map(Param::positional).collect();
                    let fun = Type::Fun(params, Box::new(variant.clone()));
                    (CtorPayload::Tuple(types), fun)
                }
                Some(Payload::Record(fields)) => {
                    let fields = self.field_types(fields);
                    for field in &fields {
                        self.fields.entry(field.name.clone()).or_default().push(id);
                    }
                    self.inline_records.insert(id);
                    let name = constructor.name.text.clone();
                    let body = DeclBody::Record(fields);
                    let params = params.clone();
                    let decl = TypeDecl {
                        name,
                        params,
                        body,
                        opaque: false,
                        no_show: false,
                        no_eq: false,
                        no_wildcard: false,
                    };
                    self.out.types.insert(id, decl);
                    self.declared_types.push(id);
                    let record = Type::Con(TyCon::Named(id), args.clone());
                    let param = Param::positional(record);
                    let fun = Type::Fun(vec![param], Box::new(variant.clone()));
                    (CtorPayload::Record, fun)
                }
            };
            let scheme = Scheme {
                vars: params.clone(),
                bounds: Vec::new(),
                declared: Vec::new(),
                ty,
            };
            self.out.def_types.insert(id, scheme);
            let name = constructor.name.text.clone();
            self.ctor_of.insert(id, (type_id, out.len()));
            out.push(CtorType { name, id, payload });
        }
        out
    }

    // Errors.

    /// Registers a variant with `@deriving(From)`. Each constructor with
    /// exactly one payload is an `impl From` of that payload's type; two of
    /// them whose payloads can be one type would make `try` ambiguous
    /// (D16).
    fn derive_from(&mut self, type_item: &TypeItem, derived: Span) {
        let from_trait = self.prelude_trait("From");
        let from = from_trait.and_then(|id| Some((id, self.out.traits.get(&id)?.members[0].0)));
        for def in &type_item.defs {
            let Some(id) = self.res.bindings.get(&def.name.span).copied() else {
                continue;
            };
            let TypeBody::Variant(constructors) = &def.body else {
                continue;
            };
            self.from_types.insert(id);
            // The derive writes the whole `impl` (D152).
            if let Some(span) = self.hand_impl(id) {
                let [to] = self
                    .show(&[&self.declared_type(id)])
                    .try_into()
                    .expect("one");
                self.report(
                    Diagnostic::error(
                        format!("`From` is both derived and implemented by hand for `{to}`"),
                        span,
                    )
                    .with_label("implemented by hand here")
                    .with_secondary(derived, "and derived here")
                    .with_help(
                        "remove `From` from `@deriving(...)` and write each conversion with \
                         an `impl`, or remove this `impl`",
                    ),
                );
            }
            let own = self.declared_type(id);
            let mut seen: Vec<(Type, &ConstructorDecl)> = Vec::new();
            for constructor in constructors {
                let Some(payload) = self.wrapped_payload(id, &constructor.name.text) else {
                    continue;
                };
                let payload = self.subst.resolve(&payload);
                // A type from the stdlib is not known yet (T33).
                if payload == Type::Error {
                    continue;
                }
                // Two payloads of one type: a parameter is one type in both.
                let earlier = (seen.iter()).find(|(ty, _)| overlap([(&own, &own), (ty, &payload)]));
                if let Some((ty, first)) = earlier {
                    let same = *ty == payload;
                    self.wrapped_twice((first, ty), (constructor, &payload));
                    if same {
                        continue;
                    }
                }
                if let (Some((trait_def, operation)), Some(ctor)) =
                    (from, self.res.bindings.get(&constructor.name.span))
                {
                    self.derived_from(trait_def, id, &payload, (operation, *ctor), derived);
                }
                seen.push((payload, constructor));
            }
        }
    }

    /// Reports two constructors of a type with `@deriving(From)` whose
    /// payloads are one type, or can be.
    fn wrapped_twice(
        &mut self,
        (first, first_ty): (&ConstructorDecl, &Type),
        (second, ty): (&ConstructorDecl, &Type),
    ) {
        let [first_shown, shown] = self.show(&[first_ty, ty]).try_into().expect("two");
        let (first_name, name) = (&first.name.text, &second.name.text);
        self.report(if first_ty == ty {
            Diagnostic::error(format!("two constructors wrap `{shown}`"), second.name.span)
                .with_label(format!("`{name}` also wraps `{shown}`"))
                .with_secondary(first.name.span, "first wrapped here")
                .with_help(
                    "`@deriving(From)` needs one constructor per error type, so `try` \
                 knows which to use; remove one, or wrap a different type",
                )
        } else {
            Diagnostic::error(
                format!("`{first_name}` and `{name}` can wrap the same type"),
                second.name.span,
            )
            .with_label(format!("this wraps `{shown}`"))
            .with_secondary(first.name.span, format!("this wraps `{first_shown}`"))
            .with_help(
                "`@deriving(From)` needs one constructor per error type, so `try` \
                 knows which to use, whatever the type arguments are; wrap one of \
                 them in a type of its own, or remove `From` and convert with `switch`",
            )
        });
    }

    /// The `impl From<payload>` that `@deriving(From)`, at `span`, gives
    /// the variant `id`: its operation is the constructor itself.
    fn derived_from(
        &mut self,
        trait_def: DefId,
        id: DefId,
        payload: &Type,
        member: (DefId, DefId),
        span: Span,
    ) {
        let for_type = self.declared_type(id);
        let args = vec![payload.clone()];
        self.subst.impls.push(ImplHead {
            trait_def,
            scheme: Scheme {
                vars: self.out.types[&id].params.clone(),
                bounds: Vec::new(),
                declared: Vec::new(),
                ty: for_type.clone(),
            },
            args: args.clone(),
            record: self.out.impls.len(),
        });
        self.out.impls.push(ImplRecord {
            trait_def,
            for_type,
            args,
            members: vec![member],
            span,
            self_var: None,
        });
    }

    /// An `impl From<...>` written by hand for the declared type `id`,
    /// which has `@deriving(From)` (D152).
    fn hand_impl(&mut self, id: DefId) -> Option<Span> {
        let from_trait = self.prelude_trait("From")?;
        let own = self.declared_type(id);
        (self.out.impls.iter())
            .find(|i| i.trait_def == from_trait && overlap([(&i.for_type, &own)]))
            .map(|i| i.span)
    }

    /// The declared type `id` with its parameters.
    fn declared_type(&self, id: DefId) -> Type {
        let params = self
            .out
            .types
            .get(&id)
            .map(|d| d.params.clone())
            .unwrap_or_default();
        Type::Con(
            TyCon::Named(id),
            params.into_iter().map(Type::Var).collect(),
        )
    }

    /// The payload type of a constructor of `type_id` with exactly one
    /// payload, as declared.
    fn wrapped_payload(&self, type_id: DefId, ctor: &str) -> Option<Type> {
        let DeclBody::Variant(ctors) = &self.out.types.get(&type_id)?.body else {
            return None;
        };
        match &ctors.iter().find(|c| c.name == ctor)?.payload {
            CtorPayload::Tuple(types) if types.len() == 1 => Some(types[0].clone()),
            _ => None,
        }
    }

    /// `try value` (§11): the `Ok` value, or a return of the error, converted
    /// into the function's error type (D16).
    fn try_expr(&mut self, span: Span, value: &Expr) -> Type {
        let ty = self.expr(value);
        let test = self.frames.last().is_some_and(|f| f.test);
        let Some((ret, set_by)) = self.frames.last().and_then(|f| f.function.clone()) else {
            if self.in_part(Part::Default) {
                self.report(
                    Diagnostic::error("`try` in the default of a parameter", span)
                        .with_label("the function cannot return this error before it runs")
                        .with_help(
                            "take an `option` with `~name=?` and use `try` in the body, or handle \
                             the error here with `try ... catch { ... }`",
                        ),
                );
                return Type::Error;
            }
            self.report(
                Diagnostic::error("`try` outside a function", span)
                    .with_label("there is no function to return the error from")
                    .with_help(
                        "use `try` inside a function that returns `result`, or handle the \
                                error here with `try ... catch { ... }`",
                    ),
            );
            return Type::Error;
        };
        let (ok, err) = match self.result_parts(&ty, value) {
            Ok(parts) => parts,
            Err(ty) => return ty,
        };
        let target = match self.subst.represent(&ret) {
            Type::Error => return ok,
            Type::Con(TyCon::Result, args) => args[1].clone(),
            Type::Var(var) if !self.subst.is_rigid(var) => {
                let ok_ret = self.subst.fresh();
                // A test without an annotation returns `Error.t`, which
                // any error converts into (D42).
                if let (true, Some(error)) = (test, self.res.error_type) {
                    let error = Type::Con(TyCon::Named(error), Vec::new());
                    let result = Type::Con(TyCon::Result, vec![ok_ret, error.clone()]);
                    self.expect(&result, span, &ret, None);
                    self.convert_error(span, &err, &error, set_by);
                    return ok;
                }
                // The function's type is still being found: it returns a
                // `result` with this error type.
                let result = Type::Con(TyCon::Result, vec![ok_ret, err.clone()]);
                self.expect(&result, span, &ret, None);
                self.out.notes.conversions.insert(span, Conversion::Same);
                return ok;
            }
            other => {
                let [shown] = self.show(&[&other]).try_into().expect("one");
                let mut diagnostic =
                    Diagnostic::error("`try` needs the function to return a `result`", span)
                        .with_label("this may return an error");
                if let Some((ret_span, _)) = set_by {
                    diagnostic = diagnostic
                        .with_secondary(ret_span, format!("the function returns `{shown}`"));
                }
                self.report(diagnostic.with_help(
                    "return `result<..., error>` from the function, or handle the error here \
                     with `try ... catch { ... }`",
                ));
                return ok;
            }
        };
        self.convert_error(span, &err, &target, set_by);
        ok
    }

    /// The `Ok` type and the error type of `value`, of type `ty`, which
    /// `try` needs to be a `result`; or, reported, the type `try` has.
    fn result_parts(&mut self, ty: &Type, value: &Expr) -> Result<(Type, Type), Type> {
        let ok = self.subst.fresh();
        let err = self.subst.fresh();
        let result = Type::Con(TyCon::Result, vec![ok.clone(), err.clone()]);
        let span = value.span;
        match self.subst.represent(ty) {
            Type::Error => return Err(Type::Error),
            Type::Con(TyCon::Option, args) => {
                self.report(
                    Diagnostic::error("`try` works on `result`, not `option`", span)
                        .with_label("this is an `option`")
                        .with_help(
                            "use `value ?? fallback` or `let Some(x) = value else { return ... }`, \
                             or turn it into a `result`: `try value->Option.okOr(error)`",
                        ),
                );
                return Err(args[0].clone());
            }
            Type::Con(TyCon::Result, _) | Type::Var(_) => {
                let origin = Origin::new(span, "`try` needs a `result`");
                if !self.expect(ty, span, &result, origin) {
                    return Err(Type::Error);
                }
            }
            other => {
                let [shown] = self.show(&[&other]).try_into().expect("one");
                self.report(
                    Diagnostic::error("`try` works on `result` values", span)
                        .with_label(format!("this is `{shown}`"))
                        .with_help("`try x` gives the `Ok` value of `x`, or returns its error"),
                );
                return Err(Type::Error);
            }
        }
        Ok((ok, err))
    }

    /// `try value catch { arms }` (§11, D410): the `Ok` value, or the arm
    /// that matches the error. Nothing leaves the function by itself.
    fn catch(&mut self, value: &Expr, arms: &[Arm], hint: Option<Type>) -> Type {
        let ty = self.expr(value);
        let (ok, err) = match self.result_parts(&ty, value) {
            Ok(parts) => parts,
            Err(ty) => (ty, Type::Error),
        };
        let hint = hint.unwrap_or_else(|| ok.clone());
        self.arms(value, &err, arms, Some((ok, value.span)), Some(hint))
    }

    /// Whether `try` can turn an error of type `from` into `to` (D16): the
    /// same type, one an `impl From` converts, as `@deriving(From)` gives,
    /// or any with Show into `Error.t`. Keeps how.
    fn convert_error(
        &mut self,
        span: Span,
        from: &Type,
        to: &Type,
        set_by: Option<(Span, &'static str)>,
    ) {
        // First with the `opaque` types of this file as the types of their
        // own they are elsewhere: `try` does the same in every file.
        self.subst.apart = true;
        let exact = self.conversion(from, to, span);
        self.subst.apart = false;
        if let Some(found) = exact.or_else(|| self.conversion(from, to, span)) {
            self.out.notes.conversions.insert(span, found);
            return;
        }
        if let Type::Con(TyCon::Named(id), _) = self.subst.shallow(to) {
            // Any error with Show converts into `Error.t` (D16).
            if Some(id) == self.res.error_type {
                let saved = self.subst.snapshot();
                if self
                    .subst
                    .require(from, Traits::of(&[Trait::Show]), span)
                    .is_ok()
                {
                    self.subst.commit(saved);
                    self.out.notes.conversions.insert(span, Conversion::Show);
                    return;
                }
                self.subst.rollback(saved);
            }
        }
        // One that nothing decides yet is `to`, unless `to` has not all that
        // is asked of it: that is what is wrong.
        if matches!(self.subst.shallow(from), Type::Var(var) if !self.subst.is_rigid(var)) {
            let [shown] = self.show(&[to]).try_into().expect("one");
            let origin = set_by.and_then(|(span, _)| {
                Origin::new(
                    span,
                    format!("the function returns errors of type `{shown}`"),
                )
            });
            self.expect(from, span, to, origin);
            return;
        }
        let [from_shown, to_shown] = self.show(&[from, to]).try_into().expect("two");
        let help = match self.subst.shallow(to) {
            Type::Con(TyCon::Named(id), _) if self.from_types.contains(&id) => format!(
                "add a constructor that wraps it to `{to_shown}`, as in `| Wrapped({from_shown})`"
            ),
            Type::Con(TyCon::Named(_), _) => format!(
                "add `@deriving(From)` to `{to_shown}` with a constructor that wraps \
                 `{from_shown}`, or convert the error with `switch`"
            ),
            _ => "convert the error with `switch` before returning it".to_string(),
        };
        let mut diagnostic = Diagnostic::error(
            format!("`try` cannot turn `{from_shown}` into `{to_shown}`"),
            span,
        )
        .with_label(format!("the error here is `{from_shown}`"));
        if let Some((ret_span, _)) = set_by {
            diagnostic = diagnostic.with_secondary(
                ret_span,
                format!("the function returns errors of type `{to_shown}`"),
            );
        }
        self.report(diagnostic.with_help(help));
    }

    /// How an error of type `from` becomes one of type `to` when they are
    /// one type, or when an `impl From<from> for to` converts it (§11,
    /// T101). Each `impl` that could is tried; one that fits binds the
    /// types.
    fn conversion(&mut self, from: &Type, to: &Type, span: Span) -> Option<Conversion> {
        if self.try_unify(from, to) {
            return Some(Conversion::Same);
        }
        let from_trait = self.prelude_trait("From")?;
        if !matches!(self.subst.shallow(to), Type::Con(TyCon::Named(_), _)) {
            return None;
        }
        let heads: Vec<ImplHead> = (self.subst.impls.iter())
            .filter(|head| head.trait_def == from_trait)
            .cloned()
            .collect();
        for head in heads {
            let saved = self.subst.snapshot();
            let (for_ty, args) = self.subst.instantiate_head(&head, Some(span));
            if self.subst.unify(&for_ty, to).is_ok() && self.subst.unify(&args[0], from).is_ok() {
                self.subst.commit(saved);
                return Some(Conversion::Impl(head.record));
            }
            self.subst.rollback(saved);
        }
        None
    }

    /// Unifies `a` and `b` when they can be, and otherwise changes nothing.
    fn try_unify(&mut self, a: &Type, b: &Type) -> bool {
        let saved = self.subst.snapshot();
        if self.subst.unify(a, b).is_ok() {
            self.subst.commit(saved);
            return true;
        }
        self.subst.rollback(saved);
        false
    }

    /// A value thrown away in statement position must not be a `result`,
    /// whose error would be lost (D11).
    fn discarded(&mut self, ty: &Type, span: Span) {
        let ty = self.subst.represent(ty);
        if let Type::Var(_) = ty {
            self.discards.push((ty.clone(), span, self.file));
        }
        if let Type::Con(TyCon::Result, _) = ty {
            self.report(
                Diagnostic::error("unused `result`", span)
                    .with_label("this `result` is thrown away, with any error in it")
                    .with_help(
                        "handle it with `try` or `switch`, or write `let _ = ...` to drop it",
                    ),
            );
        }
    }

    // Control flow.

    /// `return value`, or `return` alone for `return ()` (D21.5). It
    /// leaves the nearest function, and fits any type since it never
    /// finishes (§4).
    fn return_expr(&mut self, span: Span, value: Option<&Expr>) -> Type {
        let function = self.frames.last().and_then(|f| f.function.clone());
        let Some((ret, set_by)) = function else {
            if let Some(value) = value {
                self.expr(value);
            }
            if self.in_part(Part::Default) {
                self.report(
                    Diagnostic::error("`return` in the default of a parameter", span)
                        .with_label("a default gives the parameter its value")
                        .with_help(
                            "take an `option` with `~name=?`, and handle `None` in the body, \
                             where `return` can leave the function",
                        ),
                );
                return self.subst.fresh();
            }
            self.report(
                Diagnostic::error("`return` outside a function", span)
                    .with_label("there is no function to return from")
                    .with_help("a top-level value is its expression; remove the `return`"),
            );
            return self.subst.fresh();
        };
        let (ty, value_span) = match value {
            Some(value) => (self.expr_hinted(value, &ret), value.span),
            None => (Type::unit(), span),
        };
        let origin = set_by.and_then(|(span, label)| Origin::new(span, label));
        self.expect(&ty, value_span, &ret, origin);
        if set_by.is_none() {
            if let Some(Frame {
                function: Some((_, set_by)),
                ..
            }) = self.frames.last_mut()
            {
                *set_by = Some((span, "this `return` sets the return type"));
            }
        }
        self.subst.fresh()
    }

    /// `break` or `continue`: only in a loop of the same function.
    fn loop_jump(&mut self, expr: &Expr) {
        if self.frames.last().is_some_and(|f| f.loops > 0) {
            return;
        }
        let word = if matches!(expr.kind, ExprKind::Break) {
            "break"
        } else {
            "continue"
        };
        if self.in_part(Part::Condition) {
            self.report(
                Diagnostic::error(format!("`{word}` in the condition of a `while`"), expr.span)
                    .with_label("the condition is not inside the loop")
                    .with_help(format!(
                        "write `while true {{ ... }}`, and use `{word}` in its body"
                    )),
            );
            return;
        }
        let in_closure = self.frames.iter().rev().skip(1).any(|f| f.loops > 0);
        let help = if self.in_part(Part::Default) {
            format!("`{word}` cannot leave a loop from inside the default of a parameter")
        } else if in_closure {
            format!("`{word}` cannot leave a loop from inside a function, such as a closure")
        } else {
            format!("`{word}` works only inside `for` and `while`")
        };
        self.report(
            Diagnostic::error(format!("`{word}` outside a loop"), expr.span)
                .with_label("not inside a loop")
                .with_help(help),
        );
    }

    fn in_part(&self, part: Part) -> bool {
        self.frames.last().is_some_and(|f| f.part == Some(part))
    }

    /// The type of the condition of a `while`, which is in no loop: with
    /// `break` in it, the loop it leaves would be the `while` itself, which
    /// has not begun.
    fn condition(&mut self, cond: &Expr) -> Type {
        let Some(frame) = self.frames.last_mut() else {
            return self.expr(cond);
        };
        let loops = std::mem::take(&mut frame.loops);
        let part = frame.part.replace(Part::Condition);
        let ty = self.expr(cond);
        let frame = self.frames.last_mut().expect("still there");
        (frame.loops, frame.part) = (loops, part);
        ty
    }

    fn loop_body(&mut self, body: &Expr) {
        if let Some(frame) = self.frames.last_mut() {
            frame.loops += 1;
        }
        let ty = self.expr(body);
        self.discarded(&ty, last_value_span(body));
        if let Some(frame) = self.frames.last_mut() {
            frame.loops -= 1;
        }
    }

    /// `for x in 0 to 9` over integers (D20), or `for x in xs` over an
    /// array, a channel's receiver, or a type with `impl Iterable`, as
    /// `Map` and `Set` have (B8).
    fn for_loop(&mut self, pattern: &Pattern, iter: &ForIter, body: &Expr) -> Type {
        let element = match iter {
            ForIter::Range { start, end, down } => {
                let start_ty = self.expr(start);
                let end_ty = self.expr_hinted(end, &start_ty);
                let word = if *down { "downto" } else { "to" };
                let integer = Traits::of(&[Trait::Integer]);
                let ok = match self.subst.represent(&start_ty) {
                    Type::Con(con, _) if !con.is_integer() => {
                        let [shown] = self.show(&[&start_ty]).try_into().expect("one");
                        self.report(
                            Diagnostic::error(format!("`{word}` needs integer bounds"), start.span)
                                .with_label(format!("this is `{shown}`"))
                                .with_help(format!(
                                    "count with integers, as in `for i in 0 {word} 9`"
                                )),
                        );
                        false
                    }
                    _ => self.require(&start_ty, integer, start.span, word, start.span, None),
                };
                if ok {
                    let origin = Origin::new(start.span, "the range starts with this type");
                    self.expect(&end_ty, end.span, &start_ty, origin);
                }
                start_ty
            }
            ForIter::Each(items) => {
                let ty = self.expr(items);
                // A type of the program with an `impl Iterable` (T101). An
                // `opaque` alias without one is its representation in its
                // own file, so `for x in map` works for `opaque type t =
                // array<...>`.
                let mut seen = self.subst.shallow(&ty);
                loop {
                    if let Some(element) = self.iterable(&seen, items.span) {
                        return self.for_body(pattern, element, body);
                    }
                    match self.subst.unfold(&seen) {
                        Some(body) => seen = self.subst.shallow(&body),
                        None => break,
                    }
                }
                // `for x in rx` receives until the channel ends (§12).
                let receiver = self.stdlib_type(&seen) == Some(("Channel", "receiver"));
                match seen {
                    Type::Error => Type::Error,
                    Type::Con(_, args) if receiver => args[0].clone(),
                    Type::Con(TyCon::Array, args) => args[0].clone(),
                    Type::Var(var) if !self.subst.is_rigid(var) => {
                        let element = self.subst.fresh();
                        let array = Type::Con(TyCon::Array, vec![element.clone()]);
                        // Refused when the value needs a trait no array has.
                        self.expect(&ty, items.span, &array, None);
                        element
                    }
                    other => {
                        let [shown] = self.show(&[&other]).try_into().expect("one");
                        let help = match &other {
                            Type::Con(TyCon::Named(id), _)
                                if !self.res.stdlib_files.contains(&self.res.def(*id).file) =>
                            {
                                format!(
                                    "write `impl Iterable<...> for {shown} = {{ let toArray = \
                                     ... }}` next to the type, giving its elements as an array"
                                )
                            }
                            _ => "`for` loops over an array, a `Map`, a `Set`, a range such \
                                  as `0 to 9`, the receiver of a channel, or a type with \
                                  `impl Iterable`"
                                .to_string(),
                        };
                        self.report(
                            Diagnostic::error("`for` cannot loop over this value", items.span)
                                .with_label(format!("this is `{shown}`"))
                                .with_help(help),
                        );
                        Type::Error
                    }
                }
            }
        };
        self.for_body(pattern, element, body)
    }

    /// The element type of `ty` when an `impl Iterable` covers it (T101,
    /// D77): `for` walks the array its `toArray` gives.
    fn iterable(&mut self, ty: &Type, span: Span) -> Option<Type> {
        let shallow = self.subst.shallow(ty);
        if !matches!(shallow, Type::Con(TyCon::Named(_), _)) {
            return None;
        }
        let iterable = self.prelude_trait("Iterable")?;
        let resolved = self.subst.resolve(&shallow);
        let covered = (self.subst.impls.iter())
            .any(|head| head.trait_def == iterable && self.subst.can_be_for(head, &resolved, &[]));
        if !covered {
            return None;
        }
        let element = self.subst.fresh();
        let args = [element.clone()];
        match self.subst.require_declared(ty, iterable, &args, Some(span)) {
            Ok(()) => Some(element),
            Err(Mismatch::Trait { ty: inner, missing }) => {
                let message = self.lacks(&inner, missing);
                let help = self.trait_help(&inner, missing, None);
                self.report(
                    Diagnostic::error(message, span)
                        .with_label("its `impl Iterable` needs this")
                        .with_help(help),
                );
                Some(Type::Error)
            }
            Err(mismatch) => {
                self.unfit_iterable(ty, iterable, &mismatch, span);
                Some(Type::Error)
            }
        }
    }

    /// Reports that the `impl Iterable` that could be for `ty` is not.
    fn unfit_iterable(&mut self, ty: &Type, iterable: DefId, mismatch: &Mismatch, span: Span) {
        let [shown] = self.show(&[ty]).try_into().expect("one");
        let error = Diagnostic::error("`for` cannot loop over this value", span);
        let error = match mismatch {
            Mismatch::Declared { ty, missing } if *missing != iterable => {
                let [inner] = self.show(&[ty]).try_into().expect("one");
                let name = self.res.trait_label(*missing);
                let help = match self.is_rigid(ty) {
                    true => self.where_help(&inner, &name),
                    false => format!("write `impl {name} for {inner} = {{ ... }}`"),
                };
                error
                    .with_label(format!(
                        "its `impl Iterable` needs `{inner}` to implement `{name}`"
                    ))
                    .with_help(help)
            }
            Mismatch::Ambiguous { .. } => error
                .with_label(format!(
                    "this is `{shown}`, which more than one `impl` could be for"
                ))
                .with_help("add a type annotation"),
            _ => error
                .with_label(format!(
                    "this is `{shown}`, and its `impl Iterable` is for only some of these types"
                ))
                .with_help("write the type that the `impl` is for, or an `impl` for all of them"),
        };
        self.report(error);
    }

    /// The prelude's trait `name` (D77).
    fn prelude_trait(&self, name: &str) -> Option<DefId> {
        (self.res.traits.keys().copied())
            .find(|id| self.res.def(*id).name == name && self.is_prelude(*id))
    }

    /// The pattern of a `for` loop, matching each `element`, and its body.
    fn for_body(&mut self, pattern: &Pattern, element: Type, body: &Expr) -> Type {
        let errors = self.errors();
        self.pattern(pattern, &element);
        if self.errors() == errors {
            let missing = self.refutable(pattern);
            if !missing.is_empty() {
                let list = and_list(&missing);
                let verb = if missing.len() == 1 { "is" } else { "are" };
                self.report(
                    Diagnostic::error("this pattern might not match", pattern.span)
                        .with_label(format!("{list} {verb} not handled"))
                        .with_help("loop with a name, and match it with `switch` in the body"),
                );
            }
        }
        self.loop_body(body);
        Type::unit()
    }

    /// Whether `expr` never finishes: it always reaches `return`, `break`,
    /// `continue` or `panic`.
    fn diverges(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Return(_) | ExprKind::Break | ExprKind::Continue => true,
            // `panic(_)` only makes a function.
            ExprKind::Call { callee, args } => {
                self.is_panic(callee)
                    && !(args.iter())
                        .any(|a| matches!(a.kind, ArgKind::Placeholder | ArgKind::Partial))
            }
            ExprKind::Block(stmts) => stmts.iter().any(|stmt| match &stmt.kind {
                StmtKind::Expr(e) => self.diverges(e),
                StmtKind::Let(binding) => self.diverges(&binding.value),
                _ => false,
            }),
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => {
                self.diverges(cond)
                    || else_branch
                        .as_ref()
                        .is_some_and(|e| self.diverges(then_block) && self.diverges(e))
            }
            ExprKind::Switch { value, arms } => {
                self.diverges(value)
                    || (!arms.is_empty() && arms.iter().all(|arm| self.diverges(&arm.body)))
            }
            _ => false,
        }
    }

    fn is_panic(&self, callee: &Expr) -> bool {
        let ExprKind::Var(path) = &callee.kind else {
            return false;
        };
        let [name] = path.segments.as_slice() else {
            return false;
        };
        self.res.uses.get(&name.span).is_some_and(|id| {
            let def = self.res.def(*id);
            def.span.is_none() && def.name == "panic"
        })
    }

    // Assignment.

    /// The definitions of the names `pattern` binds.
    fn ids_in(&self, pattern: &Pattern) -> Vec<DefId> {
        let mut spans = Vec::new();
        names_in(pattern, &mut spans);
        spans
            .iter()
            .filter_map(|span| self.res.bindings.get(span).copied())
            .collect()
    }

    /// Checks that `target` can be assigned to (§4, §7): a `let mut`
    /// variable or `mut` parameter, a `mut` field, or an index, where the
    /// field or index is reached through one of those.
    fn assign_target(&mut self, target: &Expr) {
        match &target.kind {
            ExprKind::Var(_) => {
                if let Some((name, id)) = self.immutable_var(target) {
                    let message = format!("cannot assign to `{name}`, which is not mutable");
                    self.not_mutable(message, target.span, "cannot assign", &name, id);
                }
            }
            ExprKind::Field { .. } | ExprKind::Index { .. } => self.mutable_place(target, target),
            // The parser reports any other target.
            _ => {}
        }
    }

    /// Checks that `place`, a field or index or variable, can be changed
    /// in place: every field on the way is `mut`, and the variable at the
    /// root is mutable. Also used for the inout arguments of the stdlib
    /// (D9, T33).
    fn mutable_place(&mut self, place: &Expr, whole: &Expr) {
        match &place.kind {
            ExprKind::Var(_) => {
                if let Some((name, id)) = self.immutable_var(place) {
                    let message = format!("cannot change `{name}`, which is not mutable");
                    self.not_mutable(message, whole.span, "changed here", &name, id);
                }
            }
            ExprKind::Field { value, name } => {
                if self.immutable_field(value, name) {
                    return;
                }
                self.mutable_place(value, whole);
            }
            ExprKind::Index { value, .. } => self.mutable_place(value, whole),
            _ => {
                let mut help =
                    "store it in a `let mut` variable first, then change that".to_string();
                if let Some(new) = self.new_form {
                    help.push_str(&format!(", or use `{new}`, which returns a new array"));
                }
                self.report(
                    Diagnostic::error("cannot change a part of a temporary value", place.span)
                        .with_label("this value is not stored in a variable")
                        .with_help(help),
                )
            }
        }
    }

    /// The name and definition of the variable `expr`, when it is not
    /// mutable.
    fn immutable_var(&self, expr: &Expr) -> Option<(String, DefId)> {
        let ExprKind::Var(path) = &expr.kind else {
            return None;
        };
        let name = path.last();
        let id = *self.res.uses.get(&name.span)?;
        match self.res.def(id).kind {
            DefKind::Value { mutable: false, .. } => Some((name.text.clone(), id)),
            _ => None,
        }
    }

    fn not_mutable(&mut self, message: String, span: Span, label: &str, name: &str, id: DefId) {
        let help = if self.param_names.contains(&id) {
            format!("make the parameter mutable: `mut {name}`")
        } else if self.let_names.contains(&id) {
            format!("declare it with `let mut {name} = ...`")
        } else {
            format!("copy it into a mutable variable first: `let mut {name} = {name}`")
        };
        let help = match self.new_form {
            Some(new) => format!("{help}, or use `{new}`, which returns a new array"),
            None => help,
        };
        let declared = self.param_names.contains(&id) || self.let_names.contains(&id);
        let mut diagnostic = Diagnostic::error(message, span).with_label(label);
        if let Some(def) = self.res.def(id).span {
            diagnostic = diagnostic.with_secondary(def, "declared here without `mut`");
            if declared {
                let at = Span::new(def.start, def.start);
                diagnostic = diagnostic.with_fix(
                    format!("Make `{name}` mutable"),
                    vec![(at, "mut ".to_string())],
                );
            }
        }
        self.report(diagnostic.with_help(help));
    }

    /// Reports `value.name` when the field is not `mut`; returns whether it
    /// did. Fields of a type that is not known yet are not checked.
    fn immutable_field(&mut self, value: &Expr, name: &Name) -> bool {
        let Some(ty) = self.out.expr_types.get(&value.span).cloned() else {
            return false;
        };
        let Type::Con(TyCon::Named(id), _) = self.subst.represent(&ty) else {
            return false;
        };
        let Some(TypeDecl {
            name: type_name,
            body: DeclBody::Record(fields),
            ..
        }) = self.out.types.get(&id)
        else {
            return false;
        };
        let Some(field) = fields.iter().find(|f| f.name == name.text) else {
            return false;
        };
        if field.mutable {
            return false;
        }
        let text = &name.text;
        let base = match &value.kind {
            ExprKind::Var(path) => path.last().text.clone(),
            _ => "value".to_string(),
        };
        let diagnostic = Diagnostic::error(
            format!("cannot change field `{text}`, which is not `mut`"),
            name.span,
        )
        .with_label("not a `mut` field")
        .with_secondary(field.span, "declared here without `mut`")
        .with_help(format!(
            "declare it as `mut {text}` in `{type_name}`, or build a new record: \
             `{{...{base}, {text}: ...}}`"
        ));
        self.report(diagnostic);
        true
    }

    // Records.

    /// A record literal `{a: 1, b}` or `{...r, a: 1}`. Its type comes from
    /// the context, else from the spread, else from its fields (§7).
    fn record(
        &mut self,
        span: Span,
        spread: Option<&Expr>,
        fields: &[RecordField],
        hint: Option<Type>,
    ) -> Type {
        let spread_ty = spread.map(|s| (s, self.expr(s)));
        let given: Vec<&str> = fields.iter().map(|f| f.name.text.as_str()).collect();
        let from_context = [hint.as_ref(), spread_ty.as_ref().map(|(_, ty)| ty)]
            .into_iter()
            .flatten()
            .find_map(|ty| match self.subst.shallow(ty) {
                Type::Con(TyCon::Named(id), args) if self.is_record(id) => Some((id, args)),
                _ => None,
            });
        // A type from the stdlib (T33), or one with an error: nothing to
        // check.
        let context_unknown = [hint.as_ref(), spread_ty.as_ref().map(|(_, ty)| ty)]
            .into_iter()
            .flatten()
            .any(|ty| self.subst.shallow(ty) == Type::Error);
        let found = match from_context {
            Some(found) => Some(found),
            None if context_unknown => None,
            None => {
                let names: Vec<&Name> = fields.iter().map(|f| &f.name).collect();
                self.record_from_fields(span, &names, spread.is_some())
                    .map(|id| (id, self.fresh_args(id)))
            }
        };
        let Some((id, args)) = found else {
            // Still check the values, but learn nothing from them.
            for field in fields {
                let ty = self.field_value(field, None);
                self.unknown(&ty);
            }
            if let Some((_, ty)) = &spread_ty {
                self.unknown(ty);
            }
            return Type::Error;
        };
        let record = Type::Con(TyCon::Named(id), args.clone());
        if self.hidden_fields(id, span) {
            for field in fields {
                let ty = self.field_value(field, None);
                self.unknown(&ty);
            }
            return record;
        }
        if let Some((spread, ty)) = &spread_ty {
            let origin = Origin::new(span, "this record is built from it");
            self.expect(ty, spread.span, &record, origin);
        }
        let decl = self.out.types[&id].clone();
        let DeclBody::Record(declared) = &decl.body else {
            unreachable!("found a record type")
        };
        let map = decl.args_map(&args);
        let mut seen: HashMap<&str, Span> = HashMap::new();
        for field in fields {
            let text = field.name.text.as_str();
            if let Some(first) = seen.insert(text, field.name.span) {
                self.report(
                    Diagnostic::error(format!("field `{text}` is given twice"), field.name.span)
                        .with_label("given again here")
                        .with_secondary(first, "first given here")
                        .with_help("remove one of them"),
                );
            }
            let Some(decl_field) = declared.iter().find(|f| f.name == text) else {
                let names: Vec<&str> = declared.iter().map(|f| f.name.as_str()).collect();
                let help = match closest(text, names) {
                    Some(s) => format!("did you mean `{s}`?"),
                    None => format!("remove it, or use a type that has a field `{text}`"),
                };
                let diagnostic = Diagnostic::error(
                    format!("`{}` has no field `{text}`", decl.name),
                    field.name.span,
                )
                .with_label("unknown field");
                self.report(with_suggestion(diagnostic, field.name.span, help));
                let ty = self.field_value(field, None);
                self.unknown(&ty);
                continue;
            };
            let declared_ty = substitute(&decl_field.ty, &map);
            // `age: 54` stores `Some(54)`; `age: ?x` passes an option.
            let expected = if decl_field.optional && field.optional {
                Type::Con(TyCon::Option, vec![declared_ty])
            } else {
                declared_ty
            };
            if field.optional && !decl_field.optional {
                self.report(
                    Diagnostic::error(format!("field `{text}` is not optional"), field.span)
                        .with_label("`?` passes an `option` to an optional field")
                        .with_secondary(decl_field.span, "declared without `?` here")
                        .with_help(format!("remove the `?`, or declare it as `{text}?: ...`")),
                );
            }
            let ty = self.field_value(field, Some(&expected));
            let value_span = field.value.as_ref().map_or(field.name.span, |v| v.span);
            let origin = Origin::new(decl_field.span, "the field's type is declared here");
            self.expect(&ty, value_span, &expected, origin);
        }
        if spread.is_none() {
            let missing: Vec<String> = declared
                .iter()
                .filter(|f| !f.optional && !given.contains(&f.name.as_str()))
                .map(|f| format!("`{}`", f.name))
                .collect();
            if !missing.is_empty() {
                let plural = if missing.len() == 1 {
                    "field"
                } else {
                    "fields"
                };
                let list = and_list(&missing);
                let example = &missing[0];
                self.report(
                    Diagnostic::error(format!("missing {plural} {list} in `{}`", decl.name), span)
                        .with_label(format!("{list} not given"))
                        .with_help(format!(
                            "add {example} with a value, as in `{}: ...`",
                            example.trim_matches('`')
                        )),
                );
            }
        }
        record
    }

    /// Fresh arguments for the declared type `id`.
    fn fresh_args(&mut self, id: DefId) -> Vec<Type> {
        let arity = self.out.types[&id].params.len();
        (0..arity).map(|_| self.subst.fresh()).collect()
    }

    /// [`Resolution::sees_inside`], for the current file.
    fn sees_inside(&self, file: u32) -> bool {
        self.res.sees_inside(self.file, file)
    }

    /// `transparent`, the `opaque` aliases that each file sees through, where
    /// a test file has those of its module too.
    fn with_tested(&mut self, transparent: Vec<(u32, Transparent)>) -> Vec<Transparent> {
        let of_each = |checker: &mut Self, (id, own): &(u32, Transparent)| {
            checker.file = *id;
            let tested = (transparent.iter())
                .filter(|(other, aliases)| !aliases.is_empty() && checker.sees_inside(*other));
            let mut all = own.clone();
            for (_, aliases) in tested {
                all.extend(aliases.iter().map(|(con, body)| (*con, body.clone())));
            }
            all
        };
        (transparent.iter())
            .map(|entry| of_each(self, entry))
            .collect()
    }

    /// Whether `id` is a type of the current file, or of the module whose
    /// test file this is.
    fn is_own(&self, id: DefId) -> bool {
        self.sees_inside(self.res.def(id).file)
    }

    /// Whether the current file may write the name of the type `id`: it and
    /// the modules around it are visible here, and the stdlib sees no type
    /// of the program.
    fn can_name(&self, id: DefId) -> bool {
        if self.is_own(id) {
            return true;
        }
        let file = self.res.def(id).file;
        let package = |file: u32| self.res.file_packages.get(file as usize);
        let stdlib = |file: u32| file == PRELUDE_FILE || self.res.stdlib_files.contains(&file);
        if stdlib(self.file) && !stdlib(file) {
            return false;
        }
        let around = |id: &DefId| self.res.enclosing.get(id).copied().flatten();
        std::iter::successors(Some(id), around).all(|id| match self.res.def(id).visibility {
            Visibility::Private => false,
            Visibility::Public => true,
            Visibility::Package => package(file) == package(self.file),
        })
    }

    /// Whether fields alone may choose the record type `id` in the current
    /// file: it can be named and its fields read here (§7, D373).
    fn can_infer(&self, id: DefId) -> bool {
        let opaque = self.out.types.get(&id).is_some_and(|d| d.opaque);
        self.can_name(id) && (!opaque || self.is_own(id))
    }

    /// The types with a field `name` that the use of it at `at` may choose,
    /// whatever file they are in (D411): not one declared further down this
    /// file, nor one of a file that uses this one, which no annotation here
    /// could name.
    fn owners(&self, name: &str, at: Span) -> Vec<DefId> {
        (self.fields.get(name).into_iter().flatten().copied())
            .filter(|id| self.can_infer(*id) && self.declared_before(*id, at))
            .collect()
    }

    fn declared_before(&self, id: DefId, at: Span) -> bool {
        let def = self.res.def(id);
        match def.file == self.file {
            true => def.span.is_none_or(|span| span.start < at.start),
            false => self.is_own(id) || !self.near().used_by.contains(&def.file),
        }
    }

    /// The files this one uses and those that use it.
    fn near(&self) -> std::cell::Ref<'_, Near> {
        if self.near.borrow().file != Some(self.file) {
            // A test file sees what its module does.
            let own: Vec<u32> = (0..self.res.file_names.len() as u32)
                .filter(|file| self.sees_inside(*file))
                .collect();
            *self.near.borrow_mut() = Near {
                file: Some(self.file),
                uses: reached(&own, |file| self.res.file_uses.get(&file)),
                used_by: reached(&own, |file| self.res.file_used_by.get(&file)),
            };
        }
        self.near.borrow()
    }

    fn distance(&self, id: DefId) -> Distance {
        let file = self.res.def(id).file;
        if self.is_own(id) {
            Distance::Own
        } else if self.near().uses.contains(&file) {
            Distance::Used
        } else {
            Distance::Other
        }
    }

    /// Those of `ids` nearest to the current file.
    fn nearest(&self, ids: &[DefId]) -> Vec<DefId> {
        if ids.len() < 2 {
            return ids.to_vec();
        }
        let far: Vec<Distance> = ids.iter().map(|id| self.distance(*id)).collect();
        let nearest = far.iter().min().copied();
        (ids.iter().zip(&far))
            .filter(|(_, distance)| Some(**distance) == nearest)
            .map(|(id, _)| *id)
            .collect()
    }

    /// The fields of the types that may be chosen at `at`, for a
    /// suggestion.
    fn known_fields(&self, at: Span) -> Vec<&str> {
        (self.fields.iter())
            .filter(|(_, ids)| {
                (ids.iter()).any(|id| self.can_infer(*id) && self.declared_before(*id, at))
            })
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// A type with every field of `given` that the current file may not
    /// use, to say so: an `opaque` one, or a private one of this package.
    fn hidden_owner(&self, given: &[&Name]) -> Option<DefId> {
        let package = |file: u32| self.res.file_packages.get(file as usize);
        let has = |id: &DefId, name: &Name| {
            (self.fields.get(&name.text)).is_some_and(|owners| owners.contains(id))
        };
        let owners = self.fields.get(&given.first()?.text)?;
        owners.iter().copied().find(|id| {
            !self.inline_records.contains(id)
                && self.declared_before(*id, given[0].span)
                && given.iter().all(|name| has(id, name))
                && (self.can_name(*id) || package(self.res.def(*id).file) == package(self.file))
        })
    }

    /// Reports, at the field `name`, that only the private type `id` has
    /// it. `false` for a type that can be named here.
    fn private_type(&mut self, id: DefId, name: &Name) -> bool {
        if self.can_name(id) {
            return false;
        }
        let def = self.res.def(id);
        let file = &self.res.file_names[def.file as usize];
        // A type that is `pub` is in a module that is not.
        let (note, help) = match def.visibility {
            Visibility::Private => ("defined here without `pub`", "mark it `pub type`"),
            _ => (
                "its module is not `pub`",
                "mark the module it is in `pub module`",
            ),
        };
        let mut diagnostic = Diagnostic::error(
            format!("type `{}` is private to `{file}`", def.name),
            name.span,
        )
        .with_label(format!("a field of `{}`", def.name));
        if let Some(span) = def.span {
            diagnostic = diagnostic.with_secondary(span, note);
        }
        self.report(diagnostic.with_help(format!(
            "to use it from other files, {help}, or declare a type with these fields here"
        )));
        true
    }

    /// Reports a use at `span` of the fields of `id` when it is an
    /// `opaque` record of another file, and this is not the test file of
    /// its module (§9, D268); returns whether it did.
    fn hidden_fields(&mut self, id: DefId, span: Span) -> bool {
        let def = self.res.def(id);
        if !self.out.types.get(&id).is_some_and(|d| d.opaque) || self.sees_inside(def.file) {
            return false;
        }
        let [shown] = self
            .show(&[&Type::Con(TyCon::Named(id), Vec::new())])
            .try_into()
            .expect("one");
        let shown = shown.split('<').next().unwrap_or_default().to_string();
        let file = &self.res.file_names[def.file as usize];
        let module = &self.res.file_modules[def.file as usize];
        self.report(
            Diagnostic::error(
                format!("the fields of `{shown}` are private to `{file}`"),
                span,
            )
            .with_label(format!("`{shown}` is an opaque type"))
            .with_help(format!("use the functions of `{module}` instead")),
        );
        true
    }

    /// Whether `hint` is a record type whose fields are all optional, which
    /// `{}` builds (D331 (1)).
    fn all_optional_record(&mut self, hint: Option<&Type>) -> bool {
        let Some(Type::Con(TyCon::Named(id), _)) = hint.map(|t| self.subst.shallow(t)) else {
            return false;
        };
        match self.out.types.get(&id).map(|d| &d.body) {
            Some(DeclBody::Record(fields)) => {
                !fields.is_empty() && fields.iter().all(|f| f.optional)
            }
            _ => false,
        }
    }

    fn is_record(&self, id: DefId) -> bool {
        matches!(
            self.out.types.get(&id).map(|d| &d.body),
            Some(DeclBody::Record(_))
        )
    }

    /// The type of a field's value; `{name}` is `{name: name}`.
    fn field_value(&mut self, field: &RecordField, expected: Option<&Type>) -> Type {
        match &field.value {
            Some(value) => self.maybe_hinted(value, expected),
            None => {
                let path = Path {
                    segments: vec![field.name.clone()],
                    span: field.name.span,
                };
                let ty = self.name(&path);
                self.out.expr_types.insert(field.name.span, ty.clone());
                ty
            }
        }
    }

    /// The fields of the record type `id`, with whether each is optional.
    fn record_fields(&self, id: &DefId) -> Vec<(String, bool)> {
        match &self.out.types[id].body {
            DeclBody::Record(fields) => (fields.iter())
                .map(|f| (f.name.clone(), f.optional))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The record types of `owners` that a literal with the fields `given`
    /// may be of, when nothing says which: one, unless it is ambiguous.
    fn records_with(&self, owners: &[DefId], given: &[&Name], has_spread: bool) -> Vec<DefId> {
        let has_all = |id: &&DefId| {
            let declared = self.record_fields(id);
            (given.iter()).all(|f| declared.iter().any(|(n, _)| *n == f.text))
        };
        let complete = |id: &&DefId| {
            has_spread
                || (self.record_fields(id).iter())
                    .all(|(n, optional)| *optional || given.iter().any(|f| f.text == *n))
        };
        let candidates: Vec<DefId> = owners.iter().filter(has_all).copied().collect();
        if candidates.len() < 2 {
            return candidates;
        }
        let complete: Vec<DefId> = candidates.iter().filter(complete).copied().collect();
        if complete.is_empty() {
            self.nearest(&candidates)
        } else {
            self.nearest(&complete)
        }
    }

    /// The record type a literal without context builds: the one that has
    /// all its fields, preferring one that needs no other field, then the
    /// nearest one. With several, the literal needs an annotation (§7, D373,
    /// D411).
    fn record_from_fields(
        &mut self,
        span: Span,
        given: &[&Name],
        has_spread: bool,
    ) -> Option<DefId> {
        let first = *given.first()?;
        let text = &first.text;
        let mut owners = self.owners(text, first.span);
        owners.retain(|id| !self.inline_records.contains(id));
        if owners.is_empty() {
            if let Some(id) = self.hidden_owner(given) {
                // The caller reports the fields of an `opaque` type.
                return (!self.private_type(id, first)).then_some(id);
            }
            let known = self.known_fields(first.span);
            let mut diagnostic =
                Diagnostic::error(format!("no type has a field `{text}`"), first.span)
                    .with_label("unknown field");
            if let Some(s) = closest(text, known) {
                diagnostic = diagnostic
                    .with_fix(
                        format!("Change to `{s}`"),
                        vec![(first.span, s.to_string())],
                    )
                    .with_help(format!("did you mean `{s}`?"));
            }
            self.report(diagnostic);
            return None;
        }
        let shown = self.records_with(&owners, given, has_spread);
        if let [one] = shown.as_slice() {
            return Some(*one);
        }
        if shown.is_empty() {
            // No type has every field: take the one with the most, and let
            // the field checks name the extra ones.
            let count = |id: &DefId| {
                let declared = self.record_fields(id);
                given
                    .iter()
                    .filter(|f| declared.iter().any(|(n, _)| *n == f.text))
                    .count()
            };
            return owners
                .iter()
                .min_by_key(|id| (std::cmp::Reverse(count(id)), self.distance(**id)))
                .copied();
        }
        let names: Vec<String> = shown
            .iter()
            .map(|id| format!("`{}`", self.res.type_path(*id, self.file)))
            .collect();
        let first_name = self.res.type_path(shown[0], self.file);
        self.report(
            Diagnostic::error("cannot tell which record type this is", span)
                .with_label(format!("this could be {}", or_list(&names)))
                .with_help(format!(
                    "annotate it, as in `let x: {first_name} = {{...}}`"
                )),
        );
        None
    }

    /// The type of `value.name`, where `value` has type `ty`. When `ty` is
    /// not known yet, the record type is the nearest one that declares `name`,
    /// which must be the only one that near (§7, D373, D411).
    fn field(&mut self, ty: &Type, name: &Name) -> Type {
        if let Some(found) = self.derive_field(ty, name) {
            return found;
        }
        let text = &name.text;
        let (id, args) = match self.subst.represent(ty) {
            Type::Error => return Type::Error,
            Type::Con(TyCon::Named(id), args)
                if matches!(
                    self.out.types.get(&id).map(|d| &d.body),
                    Some(DeclBody::Record(_))
                ) =>
            {
                (id, args)
            }
            Type::Var(var) if !self.subst.is_rigid(var) => {
                let mut owners = self.nearest(&self.owners(text, name.span));
                if owners.is_empty() {
                    if let Some(id) = self.hidden_owner(&[name]) {
                        if self.private_type(id, name) {
                            self.subst.poison(ty);
                            return Type::Error;
                        }
                        // An `opaque` type, which is reported below.
                        owners.push(id);
                    }
                }
                match owners.as_slice() {
                    [] => {
                        let known = self.known_fields(name.span);
                        let help = closest(text, known).map(|s| format!("did you mean `{s}`?"));
                        let mut diagnostic =
                            Diagnostic::error(format!("no type has a field `{text}`"), name.span)
                                .with_label("unknown field");
                        if let Some(help) = help {
                            diagnostic = diagnostic.with_help(help);
                        }
                        self.report(diagnostic);
                        self.subst.poison(ty);
                        return Type::Error;
                    }
                    [owner] => {
                        let arity = self.out.types[owner].params.len();
                        let args: Vec<Type> = (0..arity).map(|_| self.subst.fresh()).collect();
                        let record = Type::Con(TyCon::Named(*owner), args.clone());
                        // Refused when the value needs a trait the record
                        // has not.
                        self.expect(ty, name.span, &record, None);
                        (*owner, args)
                    }
                    several => {
                        let names: Vec<String> = several
                            .iter()
                            .map(|id| format!("`{}`", self.out.types[id].name))
                            .collect();
                        let first = self.out.types[&several[0]].name.clone();
                        self.report(
                            Diagnostic::error(
                                format!("cannot tell which type has this field `{text}`"),
                                name.span,
                            )
                            .with_label(format!("`{text}` is a field of {}", or_list(&names)))
                            .with_help(format!("annotate the value's type, as in `(x: {first})`")),
                        );
                        self.subst.poison(ty);
                        return Type::Error;
                    }
                }
            }
            other => {
                let [shown] = self.show(&[&other]).try_into().expect("one");
                self.report(
                    Diagnostic::error(format!("`{shown}` has no field `{text}`"), name.span)
                        .with_label("unknown field")
                        .with_help(format!(
                            "only records have fields, and `{shown}` is not one"
                        )),
                );
                return Type::Error;
            }
        };
        if self.hidden_fields(id, name.span) {
            return Type::Error;
        }
        let decl = &self.out.types[&id];
        let DeclBody::Record(fields) = &decl.body else {
            unreachable!("checked above")
        };
        let Some(field) = fields.iter().find(|f| f.name == *text) else {
            let decl_name = decl.name.clone();
            let known: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
            let help = match closest(text, known.iter().copied()) {
                Some(s) => format!("did you mean `{s}`?"),
                None => format!("the fields of `{decl_name}` are {}", {
                    let quoted: Vec<String> = known.iter().map(|f| format!("`{f}`")).collect();
                    and_list(&quoted)
                }),
            };
            let diagnostic =
                Diagnostic::error(format!("`{decl_name}` has no field `{text}`"), name.span)
                    .with_label("unknown field");
            self.report(with_suggestion(diagnostic, name.span, help));
            return Type::Error;
        };
        let ty = substitute(&field.ty, &decl.args_map(&args));
        if field.optional {
            Type::Con(TyCon::Option, vec![ty])
        } else {
            ty
        }
    }

    // Types.

    fn type_expr(&mut self, ty: &TypeExpr) -> Type {
        match &ty.kind {
            TypeExprKind::Var(name) => match self.res.uses.get(&name.span).copied() {
                Some(id) if self.no_field_at_hand(id) => self.field_out_of_place(name.span),
                Some(id) => self.rigid(id),
                None => Type::Error,
            },
            TypeExprKind::Named { path, args } => {
                let args: Vec<Type> = args.iter().map(|a| self.type_expr(a)).collect();
                let Some(id) = self.res.uses.get(&path.last().span) else {
                    // `self`, a type in the stdlib such as `Error.t` (T33),
                    // or a name the resolver already reported.
                    return Type::Error;
                };
                let def = self.res.def(*id);
                // `self` in a trait or an `impl` (T98, T99).
                if def.kind == DefKind::TypeVar {
                    let id = *id;
                    if self.self_of_an_attribute(id, ty.span) {
                        return Type::Error;
                    }
                    return self.rigid(id);
                }
                if let Some((con, arity)) = TyCon::builtin(&def.name).filter(|_| def.span.is_none())
                {
                    if args.len() != arity {
                        self.wrong_arity(&def.name.clone(), arity, args.len(), ty.span);
                        return Type::Error;
                    }
                    return Type::Con(con, args);
                }
                let Some(decl) = self.out.types.get(id) else {
                    // A built-in name without a declaration such as
                    // `netError`, a type whose declaration had an error, or
                    // one that a derive below makes.
                    (self.named_early).push((*id, args.len(), ty.span, self.file));
                    return Type::Con(TyCon::Named(*id), args);
                };
                if args.is_empty()
                    && self.stdlib_type(&Type::Con(TyCon::Named(*id), Vec::new()))
                        == Some(("Sql", "t"))
                {
                    // `Sql.t` as it was before D140 (T226).
                    self.report(
                        Diagnostic::error("`Sql.t` needs the database's dialect", ty.span)
                            .with_label("a database of which driver?")
                            .with_help(
                                "write `Sql.t<'d>` for the database of any driver, or the \
                                 driver's own type: `Postgres.t` or `Sqlite.t`",
                            ),
                    );
                    return Type::Error;
                }
                if args.len() != decl.params.len() {
                    let (name, arity) = (decl.name.clone(), decl.params.len());
                    self.wrong_arity(&name, arity, args.len(), ty.span);
                    return Type::Error;
                }
                match &decl.body {
                    // An opaque alias stays a type of its own (D29).
                    DeclBody::Alias(body) if !decl.opaque => {
                        substitute(body, &decl.args_map(&args))
                    }
                    _ => Type::Con(TyCon::Named(*id), args),
                }
            }
            TypeExprKind::Tuple(elements) => {
                Type::Tuple(elements.iter().map(|e| self.type_expr(e)).collect())
            }
            TypeExprKind::Function { params, ret } => Type::Fun(
                params
                    .iter()
                    .map(|p| Param::positional(self.type_expr(p)))
                    .collect(),
                Box::new(self.type_expr(ret)),
            ),
        }
    }

    /// The variable for the annotation variable `id`, such as `'a`.
    fn rigid(&mut self, id: DefId) -> Type {
        if let Some(var) = self.type_vars.get(&id) {
            return var.clone();
        }
        let level = self.rigid_level(id);
        if self.copied_attribute {
            let var = self.subst.fresh_at(level);
            self.type_vars.insert(id, var.clone());
            return var;
        }
        let var = self.subst.fresh_rigid(&self.res.def(id).name, level);
        self.type_vars.insert(id, var.clone());
        if let (Type::Var(var), Some(span)) = (&var, self.res.def(id).span) {
            self.named_vars.push((*var, span));
        }
        var
    }

    /// The level of the annotation variable `id`: that of the values of its
    /// `let`, which is generic in it (D220). Not that of the code that names
    /// it first, which may be in a `let` of its own, or in the function of a
    /// field: a `let` around neither would take it for one of its own.
    fn rigid_level(&self, id: DefId) -> u32 {
        let owner = self.res.local_type_vars.get(&id);
        (self.lets.iter().rev())
            .find(|(value, _)| Some(value) == owner)
            .map_or(ITEM_LEVEL, |(_, level)| *level)
    }

    fn wrong_arity(&mut self, name: &str, arity: usize, found: usize, span: Span) {
        let takes = match arity {
            0 => "no type arguments".to_string(),
            1 => "1 type argument".to_string(),
            n => format!("{n} type arguments"),
        };
        let help = match arity {
            0 => format!("write `{name}` alone"),
            _ => {
                let params: Vec<String> = (0..arity)
                    .map(|i| format!("'{}", (b'a' + i as u8) as char))
                    .collect();
                format!("write `{name}<{}>`", params.join(", "))
            }
        };
        let given = if found == 1 { "was" } else { "were" };
        self.report(
            Diagnostic::error(
                format!("`{name}` takes {takes}, but {found} {given} given"),
                span,
            )
            .with_label("wrong number of type arguments")
            .with_help(help),
        );
    }

    // Expressions.

    fn expr(&mut self, expr: &Expr) -> Type {
        self.hint = None;
        self.infer_expr(expr)
    }

    fn maybe_hinted(&mut self, expr: &Expr, expected: Option<&Type>) -> Type {
        match expected {
            Some(expected) => self.expr_hinted(expr, expected),
            None => self.expr(expr),
        }
    }

    /// Like [`Checker::expr`], with `expected` as the hint.
    fn expr_hinted(&mut self, expr: &Expr, expected: &Type) -> Type {
        self.hint = Some(expected.clone());
        self.infer_expr(expr)
    }

    fn infer_expr(&mut self, expr: &Expr) -> Type {
        let ty = self.infer(expr);
        self.out.expr_types.insert(expr.span, ty.clone());
        ty
    }

    fn infer(&mut self, expr: &Expr) -> Type {
        let hint = self.hint.take();
        if let ExprKind::Var(path) = &expr.kind {
            self.note_expected_at(path, hint.as_ref());
        }
        // Where an `opaque` alias of this file is expected, a value of what
        // it stands for is written (D29).
        let hint = hint.map(|hint| self.subst.represent(&hint));
        match &expr.kind {
            ExprKind::Int { digits, suffix } => {
                let (negative, span) = self.literal_span(expr.span);
                if let Some(error) = check_int(digits, *suffix, negative, span) {
                    self.report(error);
                }
                self.number_literal(span, digits, negative, false);
                Type::con(int_type(*suffix))
            }
            ExprKind::Float { digits, suffix } => {
                let (negative, span) = self.literal_span(expr.span);
                if let Some(error) = check_float(digits, *suffix, span) {
                    self.report(error);
                }
                self.number_literal(span, digits, negative, true);
                Type::con(match suffix {
                    Some(FloatSuffix::F32) => TyCon::F32,
                    None => TyCon::Float,
                })
            }
            ExprKind::String(_) | ExprKind::Template(_) => {
                if let ExprKind::String(text) = &expr.kind {
                    self.strings.insert(expr.span, text.clone());
                }
                if let ExprKind::Template(parts) = &expr.kind {
                    for part in parts {
                        if let TemplatePart::Expr(e) = part {
                            let ty = self.expr(e);
                            let show = Traits::of(&[Trait::Show]);
                            self.require(&ty, show, e.span, "${}", e.span, None);
                        }
                    }
                }
                Type::con(TyCon::String)
            }
            ExprKind::Char(_) => Type::con(TyCon::Char),
            ExprKind::Bool(_) => Type::bool(),
            ExprKind::Unit => Type::unit(),
            ExprKind::Var(path) => {
                if let Some(intrinsic) = self.derive_intrinsic(expr) {
                    return self.intrinsic_value(intrinsic, expr.span);
                }
                if self.is_flag_parse(expr) {
                    self.flag_refs.push(expr.span);
                }
                if self.is_stdlib(expr, "Sql", "rows") {
                    self.rows_refs.push(expr.span);
                }
                if let Some(which) = self.serving(expr) {
                    self.serving_refs.push((expr.span, which));
                }
                if let Some(bytes) = self.embed_function(expr) {
                    self.embed_refs.push((expr.span, bytes));
                }
                let changes = self.changes_in_place(expr);
                if changes || self.gives_back(expr) {
                    let names: Vec<&str> = path
                        .segments
                        .iter()
                        .map(|name| name.text.as_str())
                        .collect();
                    let name = names.join(".");
                    let help = if changes {
                        format!(
                            "it changes the variable it is given, which a value does not have: \
                             write the call where it is needed, as in `xs->{name}(...)`"
                        )
                    } else {
                        format!(
                            "it takes back what its closure changes, so the closure is written \
                             at the call, as in `s->{name}((mut v) => ...)`"
                        )
                    };
                    self.in_place_refs.push((expr.span, name, help));
                }
                if let Some(dialect) = self.schema_function(expr) {
                    let name = dialect.function().to_string();
                    let help = format!(
                        "write the call as the value of a `let` at the top of a module, where \
                         `hex db` reads its tables: `pub let schema = {name}(\"main\", [users])`"
                    );
                    self.in_place_refs.push((expr.span, name, help));
                }
                self.note_open_use(callee_name(expr), expr.span);
                self.name(path)
            }
            ExprKind::Constructor(path) => self.constructor(path, hint.as_ref()),
            ExprKind::Block(stmts) => {
                if stmts.is_empty() {
                    if self.all_optional_record(hint.as_ref()) {
                        self.out.notes.empty_records.insert(expr.span);
                        return self.record(expr.span, None, &[], hint);
                    }
                    self.empty_blocks.insert(expr.span);
                }
                self.block(stmts, hint)
            }
            ExprKind::Tuple(elements) => {
                // A bare constructor or a record takes the expected type of
                // its place, as in an array (D367).
                let expected = match hint.as_ref().map(|h| self.subst.shallow(h)) {
                    Some(Type::Tuple(types)) if types.len() == elements.len() => Some(types),
                    _ => None,
                };
                let types = elements.iter().enumerate().map(|(i, e)| {
                    match expected.as_ref().map(|types| &types[i]) {
                        Some(t) if Self::wants_hint(e) => self.expr_hinted(e, t),
                        _ => self.expr(e),
                    }
                });
                Type::Tuple(types.collect())
            }
            ExprKind::Array(elements) => {
                let element = self.subst.fresh();
                // A bare constructor or a record takes the expected element
                // type, else that of the elements before it (D331).
                let expected = match hint.as_ref().map(|h| self.subst.shallow(h)) {
                    Some(Type::Con(TyCon::Array, args)) => args[0].clone(),
                    _ => element.clone(),
                };
                let mut first: Option<Span> = None;
                for e in elements {
                    let ty = if Self::wants_hint(e) {
                        self.expr_hinted(e, &expected)
                    } else {
                        self.expr(e)
                    };
                    let origin = first.and_then(|span| {
                        Origin::new(span, "the first element sets the element type")
                    });
                    self.expect(&ty, e.span, &element, origin);
                    first.get_or_insert(e.span);
                }
                Type::Con(TyCon::Array, vec![element])
            }
            ExprKind::Call { callee, args } => {
                if let Some(intrinsic) = self.derive_intrinsic(callee) {
                    return self.derive_call(expr.span, callee, intrinsic, None, args);
                }
                let callee_ty = match &callee.kind {
                    // `Center(...)`, `Px(8)` and `Some(Center)` take the
                    // expected type of the call (D331 (2)).
                    ExprKind::Constructor(path) => {
                        let ty = self.constructor(path, hint.as_ref());
                        self.out.expr_types.insert(callee.span, ty.clone());
                        self.call_hint = hint;
                        ty
                    }
                    _ => self.expr(callee),
                };
                self.call(expr.span, callee, callee_ty, None, args)
            }
            ExprKind::Pipe { value, func, args } => {
                if let Some(intrinsic) = self.derive_intrinsic(func) {
                    let args = args.as_deref().unwrap_or_default();
                    return self.derive_call(expr.span, func, intrinsic, Some(value), args);
                }
                // `xs[i]->Array.push(v)`: the piped value is the place (D9).
                // A bare constructor or a record piped in takes the type of the
                // function's first parameter, so the function is read
                // first: `Center->f` (D367).
                let early = Self::wants_hint(value).then(|| self.expr(func));
                let first = early.as_ref().and_then(|ty| self.first_positional(ty));
                let saved = self.in_place;
                if self.inout_arg(func, 0) {
                    self.in_place = true;
                }
                let value_ty = self.maybe_hinted(value, first.as_ref());
                self.in_place = saved;
                let func_ty = match early {
                    Some(ty) => ty,
                    None => self.expr(func),
                };
                let args = args.as_deref().unwrap_or_default();
                self.call(expr.span, func, func_ty, Some((value, value_ty)), args)
            }
            ExprKind::Index { value, index } => {
                // `xs[i] = v` and `xs[i]->Array.push` name the element. A
                // read is `option`, `None` outside the array (D343).
                let as_place = self.in_place;
                let value_ty = self.expr(value);
                let index_ty = {
                    let saved = self.in_place;
                    self.in_place = false;
                    let ty = self.expr(index);
                    self.in_place = saved;
                    ty
                };
                let element = self.subst.fresh();
                let array = Type::Con(TyCon::Array, vec![element.clone()]);
                let origin = Origin::new(index.span, "indexing needs an array");
                if !self.expect(&value_ty, value.span, &array, origin) {
                    return Type::Error;
                }
                let int = Type::con(TyCon::Int);
                let origin = Origin::new(value.span, "array indexes are `int`");
                self.expect(&index_ty, index.span, &int, origin);
                if as_place {
                    element
                } else {
                    self.index_reads.insert(expr.span);
                    Type::Con(TyCon::Option, vec![element])
                }
            }
            ExprKind::Function(function) => self.function(function, hint),
            ExprKind::Unary { op, operand } => {
                if *op == UnaryOp::Neg {
                    self.negated = Some((operand.span, expr.span));
                }
                let ty = self.expr(operand);
                match op {
                    UnaryOp::Neg => {
                        let num = Traits::of(&[Trait::Num]);
                        let minus = Span::new(expr.span.start, expr.span.start + 1);
                        self.require(&ty, num, operand.span, "-", minus, None);
                        ty
                    }
                    UnaryOp::Not => {
                        let origin = None;
                        self.expect(&ty, operand.span, &Type::bool(), origin);
                        Type::bool()
                    }
                }
            }
            ExprKind::Binary {
                op,
                op_span,
                lhs,
                rhs,
            } if *op == BinaryOp::Coalesce => self.coalesce(*op_span, lhs, rhs, hint),
            ExprKind::Binary {
                op,
                op_span,
                lhs,
                rhs,
            } => self.binary(*op, *op_span, lhs, rhs),
            ExprKind::Assign { target, value } => {
                let saved = self.in_place;
                self.in_place = true;
                let target_ty = self.expr(target);
                self.in_place = saved;
                self.assign_target(target);
                let value_ty = self.expr_hinted(value, &target_ty);
                let origin = Origin::new(target.span, "this is what is assigned to");
                self.expect(&value_ty, value.span, &target_ty, origin);
                Type::unit()
            }
            ExprKind::If {
                cond,
                then_block,
                else_branch,
            } => self.if_expr(cond, then_block, else_branch.as_deref(), hint),
            ExprKind::Switch { value, arms } => self.switch(value, arms, hint),
            ExprKind::While { cond, body } => {
                let ty = self.condition(cond);
                self.expect(&ty, cond.span, &Type::bool(), None);
                self.loop_body(body);
                Type::unit()
            }
            ExprKind::For {
                pattern,
                iter,
                body,
            } => self.for_loop(pattern, iter, body),
            ExprKind::Return(value) => self.return_expr(expr.span, value.as_deref()),
            ExprKind::Break | ExprKind::Continue => {
                self.loop_jump(expr);
                self.subst.fresh()
            }
            ExprKind::Try(value) => self.try_expr(expr.span, value),
            ExprKind::TryCatch { value, arms } => self.catch(value, arms, hint),
            ExprKind::Record { spread, fields } => {
                self.record(expr.span, spread.as_deref(), fields, hint)
            }
            ExprKind::Field { value, name } => {
                if let Some(ty) = self.derive_attr_read(expr.span, value, name) {
                    return ty;
                }
                if let Some(ty) = self.derive_self_field(expr.span, value, name) {
                    return ty;
                }
                let ty = self.expr(value);
                self.field(&ty, name)
            }
        }
    }

    /// Whether the literal at `span` has a `-` directly before it, and the
    /// span including that `-`.
    fn literal_span(&mut self, span: Span) -> (bool, Span) {
        match self.negated.take() {
            Some((operand, whole)) if operand == span => (true, whole),
            _ => (false, span),
        }
    }

    fn number_literal(&mut self, span: Span, digits: &str, negative: bool, float: bool) {
        let sign = if negative { "-" } else { "" };
        let text = format!("{sign}{digits}");
        self.literals.insert(span, NumberLiteral { text, float });
    }

    /// `xs[i]` is an `option` (D343). Where the element is expected, the
    /// read that panics is `Array.unsafeGet`.
    fn index_help(&mut self, span: Span, found: &Type) -> Option<String> {
        if !self.index_reads.contains(&span) {
            return None;
        }
        let Type::Con(TyCon::Option, _) = self.subst.shallow(found) else {
            return None;
        };
        Some(
            "`xs[i]` is an `option`, `None` when `i` is outside the array; use \
             `xs->Array.unsafeGet(i)` when `i` is an index of it"
                .to_string(),
        )
    }

    /// How to fix a mismatch between two number types (§2: nothing converts
    /// implicitly): a literal can take another suffix, an `int` converts with
    /// `Int.toFloat`.
    /// A function with optional labeled arguments given where a function
    /// without them is expected, as `Option.flatMap(Int.parse)` with
    /// `Int.parse(text, ~radix=?)` (T149): `Int.parse(_)` leaves them out.
    fn optional_help(&mut self, expected: &Type, found: &Type) -> Option<String> {
        let (Type::Fun(want, _), Type::Fun(have, _)) =
            (self.subst.shallow(expected), self.subst.shallow(found))
        else {
            return None;
        };
        let required = have.iter().filter(|p| !p.optional).count();
        let optional: Vec<String> = have
            .iter()
            .filter(|p| p.optional)
            .filter_map(|p| p.label.as_ref().map(|l| format!("`~{l}`")))
            .collect();
        if optional.is_empty() || required != want.len() {
            return None;
        }
        Some(format!(
            "this function also takes {}, which {} optional; pass it with `_`, as in \
             `Int.parse(_)`, to leave {} out",
            and_list(&optional),
            if optional.len() == 1 { "is" } else { "are" },
            if optional.len() == 1 { "it" } else { "them" },
        ))
    }

    /// How to write a record where `{}` was given (D260, D331 (1)): `{}` is
    /// a record only where one whose fields are all optional is expected,
    /// so a record with required fields names them.
    /// `unit => t` against `() => t` (R26, D368): the first takes one
    /// argument, `()`, as ReScript writes a function without arguments;
    /// in Hex that function is `() => t`.
    fn unit_param_help(&mut self, expected: &Type, found: &Type) -> Option<String> {
        let (Type::Fun(a, _), Type::Fun(b, _)) =
            (self.subst.resolve(expected), self.subst.resolve(found))
        else {
            return None;
        };
        let unit_param = |ps: &[Param]| matches!(ps, [p] if p.label.is_none() && matches!(p.ty, Type::Con(TyCon::Unit, _)));
        if !(unit_param(&a) && b.is_empty() || unit_param(&b) && a.is_empty()) {
            return None;
        }
        Some(
            "`unit => t` is a function of one argument, `()`; a function with no arguments \
             is written `() => t`, as in `let make: () => t`"
                .to_string(),
        )
    }

    fn empty_record_help(&mut self, span: Span, expected: &Type) -> Option<String> {
        if !self.empty_blocks.contains(&span) {
            return None;
        }
        let Type::Con(TyCon::Named(id), _) = self.subst.shallow(expected) else {
            return None;
        };
        let DeclBody::Record(fields) = &self.out.types.get(&id)?.body else {
            return None;
        };
        let needed: Vec<String> = fields
            .iter()
            .filter(|f| !f.optional)
            .map(|f| format!("{}: ...", f.name))
            .collect();
        if needed.is_empty() {
            return None;
        }
        Some(format!(
            "`{{}}` is an empty block, of type `unit`, not a record; give its fields: `{{{}}}`",
            needed.join(", ")
        ))
    }

    /// How to write a CSS selector given as a string where `Htmx` takes a
    /// typed one (D194): the typed form of the literal when it can be read,
    /// else how such a value is built.
    fn selector_help(&mut self, span: Span, expected: &Type, found: &Type) -> Option<String> {
        let [expected, found] = self.show(&[expected, found]).try_into().ok()?;
        if found != "string" {
            return None;
        }
        let literal = self.strings.get(&span);
        // The package htmx (D387) has the selectors as `Htmx.Css` too.
        let htmx = self.res.file_modules.iter().any(|m| m == "Htmx");
        let css = if htmx {
            "Htmx.Css"
        } else {
            "Html.Css.Selector"
        };
        match expected.as_str() {
            "Html.Css.Selector.t" => Some(match literal.and_then(|t| crate::css::selector(t)) {
                Some(hex) => {
                    let hex = hex.replace("Htmx.Css.", &format!("{css}."));
                    format!("a CSS selector is not a string: write `{hex}`")
                }
                None => {
                    let rest = if htmx {
                        "; a selector it cannot say goes in `Attr.custom`"
                    } else {
                        ""
                    };
                    format!(
                        "a CSS selector is not a string: build it with `{css}`, as \
                         `{css}.Class(\"alert\")` for `.alert` or \
                         `{css}.And([{css}.Form, {css}.Class(\"search\")])` for \
                         `form.search`{rest}"
                    )
                }
            }),
            "Htmx.target" => Some(match literal.and_then(|t| crate::css::target(t)) {
                Some(hex) => format!("a target is a value of `Htmx.target`: write `{hex}`"),
                None => "a target is a value of `Htmx.target`, not a string: `Htmx.Id(\"list\")`, \
                         `Htmx.Closest(Htmx.Css.Li)` or `Htmx.Matches(Htmx.Css.Class(\"alert\"))`"
                    .to_string(),
            }),
            _ => None,
        }
    }

    fn number_help(&mut self, span: Span, expected: &Type, found: &Type) -> Option<String> {
        let (Type::Con(want, _), Type::Con(have, _)) =
            (self.subst.shallow(expected), self.subst.shallow(found))
        else {
            return None;
        };
        let numeric = |c: TyCon| c.is_integer() || c.is_float();
        if !numeric(want) || !numeric(have) || want == have {
            return None;
        }
        let suffix = match want {
            TyCon::Int | TyCon::Float => "",
            other => other.name(),
        };
        let name = want.name();
        if let Some(literal) = self.literals.get(&span) {
            let text = &literal.text;
            let decimal = text
                .trim_start_matches('-')
                .chars()
                .all(|c| c.is_ascii_digit() || c == '_');
            let digits = match (want.is_float(), literal.float) {
                (false, false) | (true, true) => Some(text.clone()),
                (true, false) if decimal => Some(format!("{text}.0")),
                (false, true) => text
                    .strip_suffix(".0")
                    .filter(|whole| !whole.contains(['e', 'E']))
                    .map(str::to_string),
                _ => None,
            };
            if let Some(digits) = digits {
                let (negative, unsigned) = match digits.strip_prefix('-') {
                    Some(rest) => (true, rest),
                    None => (false, digits.as_str()),
                };
                let fits = if want.is_float() {
                    let float_suffix = (want == TyCon::F32).then_some(FloatSuffix::F32);
                    check_float(unsigned, float_suffix, span).is_none()
                } else {
                    check_int(unsigned, IntSuffix::parse(suffix), negative, span).is_none()
                };
                return Some(if fits {
                    format!("for `{name}`, write `{digits}{suffix}`")
                } else {
                    format!("`{text}` does not fit in `{name}`")
                });
            }
        }
        if have == TyCon::Int && want == TyCon::Float {
            return Some("convert it with `Int.toFloat`, as in `Int.toFloat(n)`".to_string());
        }
        Some(format!(
            "number types never convert implicitly; change one of them so both are `{name}` \
             or both are `{}`",
            have.name()
        ))
    }

    /// The type of a value or constructor named by `path`.
    fn name(&mut self, path: &Path) -> Type {
        let name = path.last();
        let Some(id) = self.res.uses.get(&name.span) else {
            // In a stdlib module, such as `Float.pi` (T33), or already
            // reported by the resolver.
            return Type::Error;
        };
        self.open_use(*id, name.span);
        match self.out.def_types.get(id).cloned() {
            Some(scheme) => self.subst.instantiate(&scheme, name.span),
            // A constructor of a declared type (T24).
            None => Type::Error,
        }
    }

    /// Notes a use of a value whose type its uses decide.
    fn open_use(&mut self, id: DefId, span: Span) {
        let Some(value) = self.open_values.get_mut(&id) else {
            return;
        };
        self.open_seen.push(id);
        let subst = &mut self.subst;
        let mut vars = value.vars.iter();
        if vars.any(|var| matches!(subst.shallow(&Type::Var(*var)), Type::Var(_))) {
            value.decided = Some(span);
        }
    }

    /// Remembers the value `name` of the item just checked if its type is
    /// still open.
    fn note_open_value(&mut self, name: &Name) {
        let Some(&id) = self.res.bindings.get(&name.span) else {
            return;
        };
        let Some(scheme) = self.out.def_types.get(&id) else {
            return;
        };
        let mut vars = Vec::new();
        collect_vars(&self.subst.resolve(&scheme.ty), &mut vars);
        vars.retain(|var| !scheme.vars.contains(var) && !self.subst.is_rigid(*var));
        if !vars.is_empty() {
            let decided = None;
            self.open_values.insert(id, OpenValue { vars, decided });
        }
    }

    /// The use that decided the type of a value this item uses, when that
    /// is where one of the mismatched `types` comes from: its span, and
    /// what to say there.
    fn decided_elsewhere(&mut self, at: Span, types: &[&Type]) -> Option<(Span, String)> {
        let types: Vec<Type> = types.iter().map(|ty| self.subst.resolve(ty)).collect();
        for id in self.open_seen.iter().rev().copied().collect::<Vec<_>>() {
            let value = &self.open_values[&id];
            let Some(span) = value.decided.filter(|span| *span != at) else {
                continue;
            };
            let vars = value.vars.clone();
            let ty = self.out.def_types.get(&id)?.ty.clone();
            let whole = self.subst.resolve(&ty);
            // A part of the value's type, with what the use put in it.
            let from = vars.into_iter().any(|var| {
                let decided = self.subst.resolve(&Type::Var(var));
                (types.iter()).any(|part| holds(&whole, part) && holds(part, &decided))
            });
            if from {
                let [shown] = self.show(&[&whole]).try_into().expect("one");
                let name = &self.res.def(id).name;
                return Some((span, format!("this use gives `{name}` the type `{shown}`")));
            }
        }
        None
    }

    /// A constructor in an expression, chosen from the expected type when
    /// it is written without its module (D331 (2)).
    fn constructor(&mut self, path: &Path, hint: Option<&Type>) -> Type {
        self.note_expected_at(path, hint);
        let name = path.last();
        let Some(id) = self.choose_ctor(path, hint) else {
            return Type::Error;
        };
        match self.out.def_types.get(&id).cloned() {
            Some(scheme) => self.subst.instantiate(&scheme, name.span),
            None => Type::Error,
        }
    }

    fn block(&mut self, stmts: &[Stmt], hint: Option<Type>) -> Type {
        let mut ty = Type::unit();
        let last = stmts.len().saturating_sub(1);
        for (i, stmt) in stmts.iter().enumerate() {
            ty = match &stmt.kind {
                StmtKind::Let(binding) => {
                    self.let_binding(binding);
                    Type::unit()
                }
                StmtKind::LetRec(bindings) => {
                    self.let_rec(bindings);
                    Type::unit()
                }
                StmtKind::Open(_) => Type::unit(),
                StmtKind::Expr(e) => {
                    let ty = match &hint {
                        Some(hint) if i == last => self.expr_hinted(e, hint),
                        _ => self.expr(e),
                    };
                    self.doc_line(e);
                    if i != last {
                        self.discarded(&ty, e.span);
                    }
                    ty
                }
            };
        }
        ty
    }

    /// A line `a == b` of an example in a doc comment shows both when they
    /// differ (stdlib §7).
    fn doc_line(&mut self, line: &Expr) {
        let ExprKind::Binary {
            op: BinaryOp::Eq,
            lhs,
            ..
        } = &line.kind
        else {
            return;
        };
        if !self.res.doc_lines.contains(&line.span) {
            return;
        }
        if let Some(ty) = self.out.expr_types.get(&lhs.span).cloned() {
            self.require(
                &ty,
                Traits::of(&[Trait::Show]),
                lhs.span,
                "${}",
                lhs.span,
                None,
            );
        }
    }

    /// `if` with `else`: both branches have one type. Without `else`, the
    /// body must be `unit` (D21.7).
    fn if_expr(
        &mut self,
        cond: &Expr,
        then_block: &Expr,
        else_branch: Option<&Expr>,
        hint: Option<Type>,
    ) -> Type {
        let cond_ty = self.expr(cond);
        let bool = Type::bool();
        if !matches!(self.subst.shallow(&cond_ty), Type::Var(_))
            && self.subst.unify(&bool, &cond_ty).is_err()
        {
            let [found] = self.show(&[&cond_ty]).try_into().expect("one");
            self.report(
                Diagnostic::error("mismatched types", cond.span)
                    .with_label(format!("expected `bool`, found `{found}`"))
                    .with_help(
                        "a condition must be `true` or `false`; compare with `==`, `<` and so on",
                    ),
            );
        } else {
            self.expect(&cond_ty, cond.span, &bool, None);
        }
        let then_ty = self.maybe_hinted(then_block, hint.as_ref());
        match else_branch {
            Some(else_branch) => {
                let else_ty = self.maybe_hinted(else_branch, hint.as_ref());
                let origin = Origin::new(
                    last_value_span(then_block),
                    "the first branch sets the type of the `if`",
                );
                self.expect(&else_ty, last_value_span(else_branch), &then_ty, origin);
                then_ty
            }
            None => {
                if self.subst.unify(&Type::unit(), &then_ty).is_err() {
                    let [found] = self.show(&[&then_ty]).try_into().expect("one");
                    self.report(
                        Diagnostic::error(
                            "an `if` without `else` must have type `unit`",
                            last_value_span(then_block),
                        )
                        .with_label(format!("this is `{found}`"))
                        .with_help("add an `else` branch that gives a value of the same type"),
                    );
                }
                Type::unit()
            }
        }
    }

    /// A function. With a hint, as for `u => u.name` passed to a function
    /// whose parameter type is known, unannotated parameters and the body
    /// take their types from it, so the body can already use them.
    fn function(&mut self, function: &Function, hint: Option<Type>) -> Type {
        if self.derive.is_none() {
            return self.function_body(function, hint);
        }
        let unroll = self.derive_next.take();
        self.derive_scopes.push(unroll);
        let ty = self.function_body(function, hint);
        self.derive_scopes.pop();
        ty
    }

    /// [`Checker::function`], in or out of a derive block.
    fn function_body(&mut self, function: &Function, hint: Option<Type>) -> Type {
        // Only the outermost function: closures in a test are not tests.
        let test = std::mem::take(&mut self.test_function);
        self.bounds(function);
        let (param_hints, ret_hint) = match hint.map(|h| self.subst.shallow(&h)) {
            Some(Type::Fun(params, ret)) => (Some(params), Some(*ret)),
            // Passed to something not typed yet (T33).
            Some(Type::Error) => (None, Some(Type::Error)),
            _ => (None, None),
        };
        let poisoned = ret_hint == Some(Type::Error) && param_hints.is_none();
        let mut index = 0;
        let mut params = Vec::new();
        for param in &function.params {
            // The parameter of the hint in the same place: by position, or
            // by label.
            let hint = match &param.kind {
                _ if poisoned => Some(Type::Error),
                ParamKind::Positional { .. } => {
                    index += 1;
                    param_hints
                        .as_ref()
                        .and_then(|h| positional(h).nth(index - 1))
                        .map(|p| p.ty.clone())
                }
                ParamKind::Labeled { label, .. } => param_hints
                    .as_ref()
                    .and_then(|h| h.iter().find(|p| p.label.as_ref() == Some(&label.text)))
                    .map(|p| p.ty.clone()),
            };
            let param = match &param.kind {
                ParamKind::Positional {
                    pattern,
                    annotation,
                    ..
                } => {
                    let ty = match (annotation, hint) {
                        (Some(annotation), _) => self.type_expr(annotation),
                        (None, Some(hint)) => hint,
                        (None, None) => self.subst.fresh(),
                    };
                    let errors = self.errors();
                    self.pattern(pattern, &ty);
                    if self.errors() == errors {
                        self.check_param_pattern(pattern);
                    }
                    let ids = self.ids_in(pattern);
                    self.param_names.extend(ids);
                    Param::positional(ty)
                }
                ParamKind::Labeled {
                    label,
                    annotation,
                    default,
                } => self.labeled_param(label, annotation.as_ref(), default.as_ref(), hint),
            };
            params.push(param);
        }
        let annotated = function
            .return_type
            .as_ref()
            .map(|a| (a.span, self.type_expr(a)));
        let (ret, set_by) = match annotated {
            Some((span, ty)) => (ty, Some((span, "the return type is declared here"))),
            None => (ret_hint.unwrap_or_else(|| self.subst.fresh()), None),
        };
        // One inside another, in an `impl` or in a derive is checked.
        if self.frames.len() == 1
            && self.trusted.contains(&self.file)
            && !self.in_impl
            && self.derive.is_none()
            && trust::is_typed(function)
        {
            return Type::Fun(params, Box::new(ret));
        }
        self.frames.push(Frame {
            function: Some((ret.clone(), set_by)),
            loops: 0,
            part: None,
            test,
        });
        let body = self.expr_hinted(&function.body, &ret);
        let frame = self.frames.pop().expect("pushed above");
        let origin = frame
            .function
            .and_then(|(_, set_by)| set_by)
            .and_then(|(span, label)| Origin::new(span, label));
        self.expect(&body, last_value_span(&function.body), &ret, origin);
        // A body with an error says nothing about the return type.
        if self.subst.shallow(&body) == Type::Error {
            if let Type::Var(_) = self.subst.shallow(&ret) {
                self.subst.poison(&ret);
            }
        }
        Type::Fun(params, Box::new(ret))
    }

    /// `~name`, `~name: t`, `~greeting="Hello"` or `~port: option<int>=?`
    /// (§5): a call may leave out the last two, and inside the function a
    /// `=?` parameter is an `option` of what the caller passes.
    fn labeled_param(
        &mut self,
        label: &Name,
        annotation: Option<&TypeExpr>,
        default: Option<&ParamDefault>,
        hint: Option<Type>,
    ) -> Param {
        let annotated = annotation.map(|a| (a.span, self.type_expr(a)));
        let (ty, inside) = match default {
            Some(ParamDefault::Optional) => {
                let ty = match &annotated {
                    Some((span, annotated)) => match self.subst.represent(annotated) {
                        Type::Con(TyCon::Option, args) => args[0].clone(),
                        Type::Error => Type::Error,
                        other => {
                            let [shown] = self.show(&[&other]).try_into().expect("one");
                            let text = &label.text;
                            self.report(
                                Diagnostic::error(
                                    format!("`~{text}=?` arrives as an `option`"),
                                    *span,
                                )
                                .with_label(format!("`{shown}` is not an `option`"))
                                .with_help(format!(
                                    "write `~{text}: option<{shown}>=?`, or give a default: \
                                     `~{text}: {shown}=...`"
                                )),
                            );
                            Type::Error
                        }
                    },
                    None => hint.unwrap_or_else(|| self.subst.fresh()),
                };
                let inside = Type::Con(TyCon::Option, vec![ty.clone()]);
                (ty, inside)
            }
            Some(ParamDefault::Value(value)) => {
                let ty = match (annotated, hint) {
                    (Some((_, ty)), _) => ty,
                    (None, Some(hint)) => hint,
                    (None, None) => self.subst.fresh(),
                };
                self.frames.push(Frame {
                    function: None,
                    loops: 0,
                    part: Some(Part::Default),
                    test: false,
                });
                let found = self.expr_hinted(value, &ty);
                self.frames.pop();
                let origin = annotation
                    .and_then(|a| Origin::new(a.span, "the parameter's type is declared here"));
                self.expect(&found, value.span, &ty, origin);
                (ty.clone(), ty)
            }
            None => {
                let ty = match (annotated, hint) {
                    (Some((_, ty)), _) => ty,
                    (None, Some(hint)) => hint,
                    (None, None) => self.subst.fresh(),
                };
                (ty.clone(), ty)
            }
        };
        self.bind_def(label.span, inside);
        Param {
            label: Some(label.text.clone()),
            optional: default.is_some(),
            ty,
        }
    }

    /// Checks the `where` clause, before the body so it can use the bounds:
    /// each names a built-in trait and a type variable of the signature.
    fn bounds(&mut self, function: &Function) {
        if function.bounds.is_empty() {
            return;
        }
        let mut signature = Vec::new();
        for param in &function.params {
            if let ParamKind::Positional {
                annotation: Some(annotation),
                ..
            }
            | ParamKind::Labeled {
                annotation: Some(annotation),
                ..
            } = &param.kind
            {
                type_vars_in(annotation, &mut signature);
            }
        }
        if let Some(ret) = &function.return_type {
            type_vars_in(ret, &mut signature);
        }
        for bound in &function.bounds {
            let var = &bound.var.text;
            let used = signature
                .iter()
                .any(|span| self.res.uses.get(span) == self.res.uses.get(&bound.var.span));
            // An attribute of a derive asks its `where` of the field it is
            // on, which its signature need not show (T409).
            let nothing = (self.res.uses.get(&bound.var.span).copied())
                .is_some_and(|id| self.no_field_at_hand(id));
            let field = self.derive.is_some() && var == "'field" && !nothing;
            if !used && !field {
                self.report(
                    Diagnostic::error(
                        format!("`{var}` does not appear in the function's signature"),
                        bound.var.span,
                    )
                    .with_label("not used by any parameter or the return type")
                    .with_help(format!(
                        "use `{var}` in a parameter's type, or remove this bound"
                    )),
                );
            }
            // Reported in the signature.
            if nothing {
                continue;
            }
            let path = &bound.trait_name;
            let name: Vec<&str> = path.segments.iter().map(|s| s.text.as_str()).collect();
            let name = name.join(".");
            if let Some(t) = Trait::from_name(&name) {
                if let Some(id) = self.res.uses.get(&bound.var.span) {
                    if let Type::Var(var) = self.rigid(*id) {
                        if !self.subst.has(var, t) {
                            self.not_promised(var, bound, &name);
                        }
                        self.subst.add_bound(var, t);
                    }
                }
                continue;
            }
            let declared =
                (self.res.uses.get(&path.last().span).copied()).filter(|id| !self.is_prelude(*id));
            if let Some(trait_id) = declared {
                if let Some(id) = self.res.uses.get(&bound.var.span) {
                    let level = self.rigid_level(*id);
                    if let Type::Var(var) = self.rigid(*id) {
                        if !self.subst.declared(var).iter().any(|(t, _)| *t == trait_id) {
                            self.not_promised(var, bound, &name);
                        }
                        let args = self.bound_args(trait_id, level);
                        self.subst.add_declared(var, trait_id, args);
                    }
                }
                continue;
            }
            if path.segments.len() > 1 || !BUILT_IN_TRAITS.contains(&path.last().text.as_str()) {
                // The resolver reported it.
                continue;
            }
            self.not_in_where(&name, path.span);
        }
    }

    /// Reports a `where` that asks a trait of a type variable of the `impl`
    /// or the derive around it, which does not ask for it: every type that
    /// has the trait would need it, and none was told.
    fn not_promised(&mut self, var: TyVar, bound: &Bound, asked: &str) {
        let around = if self.derive_fields.contains(&var) {
            "derive"
        } else if self.impl_vars.contains(&var) {
            "impl"
        } else if self.attribute_vars.contains(&var) {
            let name = &bound.var.text;
            let help = self.where_help(name, asked);
            return self.report(
                Diagnostic::error(
                    format!("nothing says that the `{name}` of this type has `{asked}`"),
                    bound.var.span,
                )
                .with_label(format!("`{name}` is the type's, not this function's"))
                .with_help(help),
            );
        } else {
            return;
        };
        let name = &bound.var.text;
        let help = self.where_help(name, asked);
        self.report(
            Diagnostic::error(
                format!("the `{around}` around this does not ask `{name}` for `{asked}`"),
                bound.var.span,
            )
            .with_label(format!("`{name}` is the {around}'s, not this function's"))
            .with_help(help),
        );
    }

    /// `where 'a: Iterable` or `From`: their arguments cannot be written
    /// there (T100), so a generic function cannot use them.
    fn not_in_where(&mut self, name: &str, span: Span) {
        let help = match closest(name, TRAITS) {
            Some(suggestion) => format!("did you mean `{suggestion}`?"),
            None => "the built-in traits that can be used here are `Eq`, `Ord`, `Hash`, \
                     `Show` and `Num`"
                .to_string(),
        };
        self.report(
            Diagnostic::error(format!("cannot use `{name}` in `where`"), span)
                .with_label("not a trait `where` can name")
                .with_help(help),
        );
    }

    /// A call `callee(args)`, or `first->callee(args)` (§5). Positional
    /// arguments go to the positional parameters in order, and labeled
    /// ones to their parameters in any order (D24). `...` last leaves the
    /// parameters not given to a new function; `_` makes a function of the
    /// one argument it stands for, except in a pipe, where the piped value
    /// goes there.
    fn call(
        &mut self,
        span: Span,
        callee: &Expr,
        callee_ty: Type,
        first: Option<(&Expr, Type)>,
        args: &[Arg],
    ) -> Type {
        let partial = args
            .iter()
            .find(|a| matches!(a.kind, ArgKind::Partial))
            .map(|a| a.span);
        let holes: Vec<Span> = args
            .iter()
            .filter(|a| matches!(a.kind, ArgKind::Placeholder))
            .map(|a| a.span)
            .collect();
        let call_hint = self.call_hint.take();
        self.note_open_use(callee_name(callee), span);
        let fun = self.subst.represent(&callee_ty);
        let params = match &fun {
            Type::Fun(params, _) => Some(params.clone()),
            _ => None,
        };
        // What a generic constructor's arguments take from the expected
        // result: `Some(Center)` where an `option<align>` is expected.
        let result_hint = match (&fun, call_hint) {
            (Type::Fun(_, ret), Some(hint)) => Some(((**ret).clone(), hint)),
            _ => None,
        };
        let hint_error = matches!(fun, Type::Error);
        let positional_params: Vec<Param> = params
            .as_deref()
            .map(|p| positional(p).cloned().collect())
            .unwrap_or_default();

        // The positional arguments in order, typed with their parameter's
        // type as a hint.
        let piped_into_hole = first.is_some() && !holes.is_empty();
        let mut slots: Vec<Slot> = Vec::new();
        // The expression of each slot, for the inout check (D9).
        let mut slot_exprs: Vec<Option<&Expr>> = Vec::new();
        // `Postgres.schema("name", [users, orders])` (D140 point 6).
        let schema = self.schema_function(callee);
        if let Some(dialect) = schema {
            self.in_place_callees.insert(callee.span);
            let mut given: Vec<&Expr> = first.as_ref().map(|(e, _)| *e).into_iter().collect();
            given.extend(args.iter().filter_map(|a| match &a.kind {
                ArgKind::Positional(value) => Some(value),
                _ => None,
            }));
            self.schema_call(span, dialect, &given, partial.or(holes.first().copied()));
        }
        let first_value = first.as_ref().map(|(value, _)| *value);
        let mut piped = first;
        if !piped_into_hole {
            if let Some((value, ty)) = piped.take() {
                slots.push(Slot::Given(value.span, ty));
                slot_exprs.push(Some(value));
            }
        }
        for arg in args {
            let (slot, value) = match &arg.kind {
                ArgKind::Positional(value) => {
                    // The row of `Query.insert(users, {...})` is the table's
                    // insert type, which its parameter cannot name (T182).
                    let insert = (slots.len() == 1)
                        .then(|| self.insert_row_type(callee, &slots[0]))
                        .flatten();
                    let hint = if let Some(insert) = &insert {
                        Some(insert.clone())
                    } else if hint_error {
                        Some(Type::Error)
                    } else {
                        positional_params.get(slots.len()).map(|p| {
                            // A closure's hint takes what the arguments
                            // before it tell: in `router->Http.get(path,
                            // req => ...)` its error type is the router's
                            // (T75).
                            if matches!(value.kind, ExprKind::Function(_)) {
                                self.hint_after(&slots, &positional_params, &p.ty)
                            } else if Self::wants_hint(value) {
                                // A bare constructor or a record takes the
                                // expected result's type, else what the
                                // arguments before it tell: `xs->Array.push(
                                // Center)` with `xs: array<align>` (D367),
                                // and `items->Array.push({id: 1})` (T80).
                                let from_result = result_hint
                                    .as_ref()
                                    .map(|(ret, hint)| self.arg_hint(&p.ty, ret, hint))
                                    .filter(|h| !matches!(self.subst.shallow(h), Type::Var(_)));
                                match from_result {
                                    Some(h) => h,
                                    None => self.hint_after(&slots, &positional_params, &p.ty),
                                }
                            } else {
                                p.ty.clone()
                            }
                        })
                    };
                    // The tables of a schema, each of its own row type.
                    let tables = (schema.is_some() && slots.len() == 1)
                        .then(|| self.schema_tables(value))
                        .flatten();
                    let ty = match tables {
                        Some(ty) => ty,
                        None => {
                            // `Array.push(xs, v)`: argument 0 is the place.
                            let saved = self.in_place;
                            if self.inout_arg(callee, slots.len()) {
                                self.in_place = true;
                            }
                            let ty = self.maybe_hinted(value, hint.as_ref());
                            self.in_place = saved;
                            ty
                        }
                    };
                    if let Some(insert) = &insert {
                        self.expect(&ty, value.span, insert, None);
                    }
                    (Slot::Given(value.span, ty), Some(value))
                }
                ArgKind::Placeholder => match piped.take() {
                    Some((value, ty)) => (Slot::Given(value.span, ty), Some(value)),
                    None => (Slot::Hole, None),
                },
                ArgKind::Labeled { .. } | ArgKind::Partial => continue,
            };
            slots.push(slot);
            slot_exprs.push(value);
        }
        self.inout_args(callee, &slot_exprs);
        if partial.is_none()
            && holes.is_empty()
            && (self.changes_in_place(callee) || self.gives_back(callee))
        {
            self.in_place_callees.insert(callee.span);
        }
        self.gives_back_arg(callee, &slot_exprs);
        let mut labeled: Vec<(&Name, Span, Type)> = Vec::new();
        for arg in args {
            let ArgKind::Labeled { label, value } = &arg.kind else {
                continue;
            };
            let hint = if hint_error {
                Some(Type::Error)
            } else {
                params.as_deref().and_then(|p| {
                    p.iter()
                        .find(|p| p.label.as_ref() == Some(&label.text))
                        .map(|p| p.ty.clone())
                })
            };
            let (at, ty) = match value {
                Some(value) => (value.span, self.maybe_hinted(value, hint.as_ref())),
                // `~name` passes the variable `name`.
                None => {
                    let path = Path {
                        segments: vec![label.clone()],
                        span: label.span,
                    };
                    let ty = self.name(&path);
                    self.out.expr_types.insert(label.span, ty.clone());
                    (label.span, ty)
                }
            };
            labeled.push((label, at, ty));
        }

        let give_up = |checker: &mut Self, slots: &[Slot], labeled: &[(&Name, Span, Type)]| {
            for slot in slots {
                if let Slot::Given(_, ty) = slot {
                    checker.unknown(ty);
                }
            }
            for (_, _, ty) in labeled {
                checker.unknown(ty);
            }
            Type::Error
        };
        if let [_, second, ..] = holes.as_slice() {
            self.report(
                Diagnostic::error("only one `_` is allowed in a call", *second)
                    .with_label("a second `_`")
                    .with_help("write the function out instead, as in `(a, b) => f(a, b)`"),
            );
            return give_up(self, &slots, &labeled);
        }
        if let (Some(at), Some(hole)) = (partial, holes.first()) {
            self.report(
                Diagnostic::error("`_` and `...` cannot be used together", at)
                    .with_label("`...` here")
                    .with_secondary(*hole, "`_` here")
                    .with_help(
                        "`_` makes a function of one argument, and `...` a function of all the \
                         missing ones; keep one of them",
                    ),
            );
            return give_up(self, &slots, &labeled);
        }

        let (params, ret) = match fun {
            Type::Fun(params, ret) => (params, *ret),
            Type::Error => return give_up(self, &slots, &labeled),
            Type::Var(_) => {
                if partial.is_some() || slots.iter().any(|s| matches!(s, Slot::Hole)) {
                    let at = partial.or(holes.first().copied()).unwrap_or(span);
                    self.report(
                        Diagnostic::error("cannot tell which arguments this function takes", at)
                            .with_label("needs the function's parameters")
                            .with_secondary(callee.span, "the type of this is not known yet")
                            .with_help("annotate its type, as in `(f: (int, int) => int)`"),
                    );
                    return give_up(self, &slots, &labeled);
                }
                let ret = self.subst.fresh();
                let mut params: Vec<Param> = slots
                    .iter()
                    .map(|slot| match slot {
                        Slot::Given(_, ty) => Param::positional(ty.clone()),
                        Slot::Hole => unreachable!("checked above"),
                    })
                    .collect();
                params.extend(labeled.iter().map(|(label, _, ty)| Param {
                    label: Some(label.text.clone()),
                    optional: false,
                    ty: ty.clone(),
                }));
                let fun = Type::Fun(params, Box::new(ret.clone()));
                self.expect(&callee_ty, callee.span, &fun, None);
                return ret;
            }
            _ if matches!(callee.kind, ExprKind::Constructor(_)) => {
                let name = &self.written_name(callee);
                self.report(
                    Diagnostic::error(format!("`{name}` takes no payload"), span)
                        .with_label("given a payload here")
                        .with_help(format!("write `{name}` without parentheses")),
                );
                return give_up(self, &slots, &labeled);
            }
            other => {
                let [found] = self.show(&[&other]).try_into().expect("one");
                self.report(
                    Diagnostic::error("this is not a function", callee.span)
                        .with_label(format!("it has type `{found}`"))
                        .with_help("only functions and constructors with a payload can be called"),
                );
                return give_up(self, &slots, &labeled);
            }
        };

        // `Ok()` is `Ok(())` (D21.4).
        if slots.is_empty()
            && labeled.is_empty()
            && matches!(callee.kind, ExprKind::Constructor(_))
            && params.len() == 1
        {
            slots.push(Slot::Given(span, Type::unit()));
        }
        let positional_params: Vec<&Param> = positional(&params).collect();
        if slots.len() > positional_params.len() {
            self.wrong_arg_count(span, callee, &params, slots.len());
            give_up(self, &slots, &labeled);
            return ret;
        }
        let origin = || Origin::new(callee.span, "the parameter's type comes from here");
        let mut hole = None;
        for (slot, param) in slots.iter().zip(&positional_params) {
            match slot {
                Slot::Given(at, ty) => {
                    self.expect(ty, *at, &param.ty, origin());
                }
                Slot::Hole => hole = Some(param.ty.clone()),
            }
        }
        let mut given: Vec<(&str, Span)> = Vec::new();
        // Labels a misspelled one was taken for, not reported as missing.
        let mut meant: Vec<String> = Vec::new();
        for (label, at, ty) in &labeled {
            let text = label.text.as_str();
            if let Some((_, first)) = given.iter().find(|(l, _)| *l == text) {
                self.report(
                    Diagnostic::error(format!("`~{text}` is given twice"), label.span)
                        .with_label("given again here")
                        .with_secondary(*first, "first given here")
                        .with_help("remove one of them"),
                );
                self.unknown(ty);
                continue;
            }
            given.push((text, label.span));
            match params.iter().find(|p| p.label.as_deref() == Some(text)) {
                Some(param) => {
                    self.expect(ty, *at, &param.ty, origin());
                }
                None => {
                    meant.extend(self.unknown_label(callee, label, &params));
                    self.unknown(ty);
                }
            }
        }

        // The parameters no argument went to, in declaration order.
        let mut index = 0;
        let missing: Vec<Param> = params
            .iter()
            .filter(|p| match &p.label {
                None => {
                    index += 1;
                    index > slots.len()
                }
                Some(label) => !given.iter().any(|(l, _)| l == label),
            })
            .cloned()
            .collect();
        if partial.is_some() {
            // The optional parameters stay open too.
            return Type::Fun(missing, Box::new(ret));
        }
        if missing.iter().any(|p| p.label.is_none()) {
            self.wrong_arg_count(span, callee, &params, slots.len());
            return ret;
        }
        let required: Vec<String> = missing
            .iter()
            .filter(|p| !p.optional)
            .filter_map(|p| p.label.as_ref())
            .filter(|l| !meant.contains(l))
            .map(|l| format!("`~{l}`"))
            .collect();
        if !required.is_empty() {
            let (message, label) = match required.as_slice() {
                [one] => (
                    format!("missing the labeled argument {one}"),
                    format!("{one} is not given"),
                ),
                _ => (
                    format!("missing the labeled arguments {}", and_list(&required)),
                    format!("{} are not given", and_list(&required)),
                ),
            };
            let first = required[0].trim_matches('`').to_string();
            self.report(
                Diagnostic::error(message, span)
                    .with_label(label)
                    .with_help(format!(
                        "pass `{first}=...`, or write `...` last for partial application"
                    )),
            );
        }
        match hole {
            Some(ty) => Type::Fun(vec![Param::positional(ty)], Box::new(ret)),
            None => {
                if self.is_flag_parse(callee) {
                    self.flag_calls.push(span);
                    self.flag_callees.insert(callee.span);
                }
                if self.is_stdlib(callee, "Sql", "rows") {
                    self.rows_calls.push(span);
                    self.rows_callees.insert(callee.span);
                }
                if let Some(which) = self.serving(callee) {
                    self.serving_callees.insert(callee.span);
                    let values: Vec<&Expr> = (first_value.into_iter())
                        .chain(args.iter().filter_map(|arg| match &arg.kind {
                            ArgKind::Positional(value) => Some(value),
                            _ => None,
                        }))
                        .collect();
                    self.serving_call(which, &values, &ret, span);
                }
                if let Some(bytes) = self.embed_function(callee) {
                    self.embed_callees.insert(callee.span);
                    let path = first_value.or_else(|| {
                        args.iter().find_map(|arg| match &arg.kind {
                            ArgKind::Positional(value) => Some(value),
                            _ => None,
                        })
                    });
                    self.embed_call(span, bytes, path);
                }
                ret
            }
        }
    }

    /// Whether `callee` is `Flag.parse`.
    /// `Sql.rows` reads each row with the `fromSql` of a record with
    /// `@deriving(Sql)`, which the compiler writes, so the record must be
    /// known where it is called (T132).
    fn check_rows_calls(&mut self) {
        for span in std::mem::take(&mut self.rows_refs) {
            if self.rows_callees.contains(&span) {
                continue;
            }
            self.report(
                Diagnostic::error("Sql.rows must be called directly", span)
                    .with_label("used here as a value")
                    .with_help("call it on a result set: `rs->Sql.rows`"),
            );
        }
        for span in std::mem::take(&mut self.rows_calls) {
            let Some(ty) = self.out.expr_types.get(&span).cloned() else {
                continue;
            };
            let row = match self.subst.resolve(&ty) {
                Type::Con(TyCon::Result, args) => match args.first().map(|a| self.subst.resolve(a))
                {
                    Some(Type::Con(TyCon::Array, items)) if !items.is_empty() => {
                        self.subst.resolve(&items[0])
                    }
                    _ => continue,
                },
                _ => continue,
            };
            self.require_sql_row(&row, span);
        }
    }

    fn require_sql_row(&mut self, ty: &Type, span: Span) {
        let ty = self.subst.shallow(ty);
        if let Type::Var(var) = ty {
            if self.generic.contains(&var) && !self.subst.is_rigid(var) {
                return;
            }
            let (message, label, help) = if self.subst.is_rigid(var) {
                (
                    "Sql.rows needs a concrete record type",
                    "the row type could be any type here",
                    "call `Sql.rows` where the record is known; only records with \
                     `@deriving(Sql)` can be read",
                )
            } else {
                (
                    "Sql.rows needs to know the type of its rows",
                    "the row type is not known yet",
                    "annotate the result, as in `let users: array<user> = rs->Sql.rows?`",
                )
            };
            self.report(
                Diagnostic::error(message, span)
                    .with_label(label)
                    .with_help(help),
            );
            return;
        }
        if let Type::Con(TyCon::Named(id), _) = ty {
            if self.out.sql.contains_key(&id) {
                return;
            }
            let name = self.res.def(id).name.clone();
            self.report(
                Diagnostic::error(format!("`{name}` has no `@deriving(Sql)`"), span)
                    .with_label("Sql.rows reads rows into a record with `@deriving(Sql)`")
                    .with_help(format!("add `@deriving(Sql)` above `type {name}`")),
            );
            return;
        }
        let [shown] = self.show(&[&ty]).try_into().expect("one");
        self.report(
            Diagnostic::error(format!("Sql.rows cannot read rows as `{shown}`"), span)
                .with_label("not a record")
                .with_help(
                    "read rows into a record with `@deriving(Sql)`, as in `type user = {id: int}`",
                ),
        );
    }

    /// Whether `callee` names the stdlib's `Flag.parse`, by any name the
    /// program gives that module; a `parse` in a `flag.hex` of the
    /// program's own is not it.
    fn is_flag_parse(&self, callee: &Expr) -> bool {
        self.is_stdlib(callee, "Flag", "parse")
    }

    /// `Flag.parse` only accepts a record with `@deriving(Flag)` (D39).
    /// The compiler writes a parser for each such record, so the record must
    /// be known where `Flag.parse` is called (T59a).
    fn check_flag_calls(&mut self) {
        for span in std::mem::take(&mut self.flag_refs) {
            if self.flag_callees.contains(&span) {
                continue;
            }
            self.report(
                Diagnostic::error("Flag.parse must be called directly", span)
                    .with_label("used here as a value")
                    .with_help("call it with all its arguments: `Flag.parse(args, ~defaults=...)`"),
            );
        }
        let spans = std::mem::take(&mut self.flag_calls);
        for span in spans {
            let Some(ty) = self.out.expr_types.get(&span).cloned() else {
                continue;
            };
            let ty = self.subst.resolve(&ty);
            let record = match &ty {
                Type::Con(TyCon::Result, args) if !args.is_empty() => self.subst.resolve(&args[0]),
                other => other.clone(),
            };
            self.require_flags(&record, span);
        }
    }

    fn require_flags(&mut self, ty: &Type, span: Span) {
        let ty = self.subst.shallow(ty);
        if let Type::Var(var) = ty {
            if self.subst.is_rigid(var) {
                let [shown] = self.show(&[&ty]).try_into().expect("one");
                self.report(
                    Diagnostic::error("Flag.parse needs a concrete record type", span)
                        .with_label(format!("`{shown}` could be any type here"))
                        .with_help(
                            "call `Flag.parse` where the record is known; a generic \
                             function cannot pass its type on, because only records \
                             with `@deriving(Flag)` can be read",
                        ),
                );
                return;
            }
            if self.generic.contains(&var) {
                return;
            }
            self.report(
                Diagnostic::error("Flag.parse needs a record type", span)
                    .with_label("the record type is not known yet")
                    .with_help(
                        "pass `~defaults={...}`, or annotate the result: \
                         `let opts: options = Flag.parse(args)?`",
                    ),
            );
            return;
        }
        let Type::Con(TyCon::Named(id), _) = ty else {
            let [shown] = self.show(&[&ty]).try_into().expect("one");
            self.report(
                Diagnostic::error(format!("Flag.parse cannot read `{shown}`"), span)
                    .with_label("not a record")
                    .with_help("derive flags for a record, as in `type options = {port: int}`"),
            );
            return;
        };
        if self.out.flags.contains(&id) {
            return;
        }
        let name = self.res.def(id).name.clone();
        let kind = match self.out.types.get(&id).map(|d| &d.body) {
            Some(DeclBody::Record(_)) => "has no `@deriving(Flag)`",
            _ => "is not a record with `@deriving(Flag)`",
        };
        self.report(
            Diagnostic::error(format!("`{name}` {kind}"), span)
                .with_label("Flag.parse only reads a record derived with `@deriving(Flag)`")
                .with_help(format!(
                    "add `@deriving(Flag)` above `type {name}`, or parse a record that has it"
                )),
        );
    }

    /// Checks `@deriving(Flag)`: a concrete record whose fields are `int`,
    /// `float`, `bool`, `string`, or `option` of those (D39).
    /// `hint`, the type of the parameter after `slots`, with the types the
    /// arguments in `slots` give its variables when they match their
    /// parameters; as it is when they do not, so errors are found where
    /// they were.
    fn hint_after(&mut self, slots: &[Slot], params: &[Param], hint: &Type) -> Type {
        if slots.is_empty() {
            return hint.clone();
        }
        let trial = self.subst.snapshot();
        let mut fits = true;
        for (slot, param) in slots.iter().zip(params) {
            if let Slot::Given(_, ty) = slot {
                if self.subst.unify(ty, &param.ty).is_err() {
                    fits = false;
                    break;
                }
            }
        }
        let hinted = if fits {
            self.subst.resolve(hint)
        } else {
            hint.clone()
        };
        self.subst.rollback(trial);
        hinted
    }

    /// Checks that the closure `Shared.modify` changes the value with is
    /// written at the call with a `mut` parameter, which the compiler has it
    /// give back (D56).
    fn gives_back_arg(&mut self, callee: &Expr, args: &[Option<&Expr>]) {
        let ExprKind::Var(path) = &callee.kind else {
            return;
        };
        let Some(&index) = self
            .res
            .uses
            .get(&path.last().span)
            .and_then(|id| self.res.gives_back.get(id))
        else {
            return;
        };
        let Some(Some(arg)) = args.get(index) else {
            return;
        };
        let shown: Vec<&str> = path.segments.iter().map(|s| s.text.as_str()).collect();
        let shown = shown.join(".");
        let diagnostic = match &arg.kind {
            ExprKind::Function(function) => match function.params.first().map(|p| &p.kind) {
                Some(ParamKind::Positional {
                    mutable: true,
                    pattern,
                    ..
                }) => {
                    if matches!(pattern.kind, PatternKind::Var(_)) {
                        self.out.gives_back.insert(arg.span);
                        return;
                    }
                    Diagnostic::error(
                        format!("the closure given to `{shown}` must name the value it changes"),
                        pattern.span,
                    )
                    .with_label("a pattern takes copies of its parts, so changes are lost")
                    .with_help("write `(mut v) => ...`, and set `v` to the new value")
                }
                Some(ParamKind::Positional { pattern, .. }) => {
                    let name = match &pattern.kind {
                        PatternKind::Var(name) => name.text.clone(),
                        _ => "v".to_string(),
                    };
                    Diagnostic::error(
                        format!("the closure given to `{shown}` must take the value as `mut`"),
                        function.params[0].span,
                    )
                    .with_label(format!("`{name}` is not `mut`, so changes to it are lost"))
                    .with_help(format!(
                        "write `(mut {name}) => ...`; to only read the value, use `Shared.get`"
                    ))
                }
                _ => Diagnostic::error(
                    format!("the closure given to `{shown}` must take the value as `mut`"),
                    arg.span,
                )
                .with_label("it takes no value")
                .with_help("write `(mut v) => ...`"),
            },
            _ => Diagnostic::error(
                format!("`{shown}` needs a closure written at the call"),
                arg.span,
            )
            .with_label("a function value cannot give its changes back")
            .with_help(format!(
                "write the closure here, as in `s->{shown}((mut v) => ...)`, and change `v` in it"
            )),
        };
        self.report(diagnostic);
    }

    /// The type of the row `Query.insert` takes, when `callee` is it and
    /// `table`, its first argument, is the table of a record with
    /// `@deriving(Query.Table)`: the insert type the derive made
    /// (`userInsert`, T182).
    fn insert_row_type(&mut self, callee: &Expr, table: &Slot) -> Option<Type> {
        if !self.is_stdlib(callee, "Query", "insert") {
            return None;
        }
        let Slot::Given(_, ty) = table else {
            return None;
        };
        let Type::Con(TyCon::Named(_), args) = self.subst.resolve(ty) else {
            return None;
        };
        let Some(Type::Con(TyCon::Named(row), _)) = args.first().map(|a| self.subst.resolve(a))
        else {
            return None;
        };
        let insert = *self.out.derived_types.get(&(row, "insert".to_string()))?;
        Some(Type::Con(TyCon::Named(insert), Vec::new()))
    }

    /// Whether `callee` names the stdlib function `module.name`: the one
    /// defined in that file of the stdlib, whatever name the module has
    /// where it is called (D138).
    fn is_stdlib(&self, callee: &Expr, module: &str, name: &str) -> bool {
        let ExprKind::Var(path) = &callee.kind else {
            return false;
        };
        let Some(&id) = self.res.uses.get(&path.last().span) else {
            return false;
        };
        let def = self.res.def(id);
        def.name == name
            && self.res.stdlib_files.contains(&def.file)
            && self
                .res
                .file_modules
                .get(def.file as usize)
                .map(String::as_str)
                == Some(module)
    }

    /// Whether `callee` names a stdlib function that changes one of its
    /// arguments in place (D9).
    fn changes_in_place(&self, callee: &Expr) -> bool {
        let ExprKind::Var(path) = &callee.kind else {
            return false;
        };
        (self.res.uses.get(&path.last().span)).is_some_and(|id| self.res.inout.contains_key(id))
    }

    /// Whether `callee` is a function such as `Shared.modify`, whose
    /// closure gives its changes back (D56).
    fn gives_back(&self, callee: &Expr) -> bool {
        let ExprKind::Var(path) = &callee.kind else {
            return false;
        };
        (self.res.uses.get(&path.last().span))
            .is_some_and(|id| self.res.gives_back.contains_key(id))
    }

    /// `Array.push` and the like named other than as the callee of a call
    /// with all its arguments: `let f = Array.push`. What `f` is called
    /// with is a value, not the variable to change; and a closure given to
    /// `let f = Shared.modify` could not give its changes back.
    fn check_in_place_refs(&mut self) {
        for (span, name, help) in std::mem::take(&mut self.in_place_refs) {
            if self.in_place_callees.contains(&span) {
                continue;
            }
            self.report(
                Diagnostic::error(format!("`{name}` must be called directly"), span)
                    .with_label("used here as a value")
                    .with_help(help),
            );
        }
    }

    /// Whether argument `index` of `callee` is changed in place (D9).
    fn inout_arg(&self, callee: &Expr, index: usize) -> bool {
        let ExprKind::Var(path) = &callee.kind else {
            return false;
        };
        self.res
            .uses
            .get(&path.last().span)
            .and_then(|id| self.res.inout.get(id))
            .is_some_and(|indices| indices.contains(&index))
    }

    /// Checks that the arguments a stdlib function changes in place, such
    /// as the array of `Array.push`, are places that can change (D9).
    fn inout_args(&mut self, callee: &Expr, args: &[Option<&Expr>]) {
        let ExprKind::Var(path) = &callee.kind else {
            return;
        };
        let Some(indices) = self
            .res
            .uses
            .get(&path.last().span)
            .and_then(|id| self.res.inout.get(id))
        else {
            return;
        };
        self.new_form = if self.is_stdlib(callee, "Array", "sort") {
            Some("Array.toSorted")
        } else if self.is_stdlib(callee, "Array", "reverse") {
            Some("Array.toReversed")
        } else {
            None
        };
        for index in indices.clone() {
            if let Some(Some(arg)) = args.get(index) {
                self.mutable_place(arg, arg);
            }
        }
        self.new_form = None;
    }

    /// Reports a label `callee` does not take; returns the label it
    /// suggests instead, if any.
    fn unknown_label(&mut self, callee: &Expr, label: &Name, params: &[Param]) -> Option<String> {
        let text = &label.text;
        let labels: Vec<&str> = params.iter().filter_map(|p| p.label.as_deref()).collect();
        let name = match self.written_name(callee) {
            name if name.is_empty() => "this function".to_string(),
            name => format!("`{name}`"),
        };
        let mut diagnostic =
            Diagnostic::error(format!("{name} has no parameter `~{text}`"), label.span)
                .with_label("unknown label");
        let near = closest(text, labels.iter().copied()).map(str::to_string);
        diagnostic = match (&near, labels.as_slice()) {
            (Some(near), _) => diagnostic.with_help(format!("did you mean `~{near}`?")),
            (None, []) => diagnostic.with_help(format!(
                "{name} takes no labeled arguments; pass the value without `~{text}=`"
            )),
            (None, labels) => {
                let labels: Vec<String> = labels.iter().map(|l| format!("`~{l}`")).collect();
                diagnostic.with_help(format!("its labeled parameters are {}", and_list(&labels)))
            }
        };
        self.report(diagnostic);
        near
    }

    /// The name a constructor expression is written with.
    fn written_name(&self, callee: &Expr) -> String {
        match &callee.kind {
            ExprKind::Constructor(path) | ExprKind::Var(path) => path.last().text.clone(),
            _ => String::new(),
        }
    }

    fn wrong_arg_count(&mut self, span: Span, callee: &Expr, params: &[Param], found: usize) {
        let expected = positional(params).count();
        let labels: Vec<String> = params
            .iter()
            .filter_map(|p| p.label.as_ref().map(|l| format!("`~{l}=...`")))
            .collect();
        let plural = |n: usize| if n == 1 { "argument" } else { "arguments" };
        let unit_only = matches!(params, [p] if p.label.is_none()
            && matches!(self.subst.resolve(&p.ty), Type::Con(TyCon::Unit, _)));
        self.report(
            Diagnostic::error(
                format!(
                    "this function takes {expected} {}, but {found} {} given",
                    plural(expected),
                    if found == 1 { "was" } else { "were" },
                ),
                span,
            )
            .with_label(format!("{found} {}", plural(found)))
            .with_secondary(
                callee.span,
                format!("takes {expected} {}", plural(expected)),
            )
            .with_help(if found == 1 && self.is_stdlib(callee, "Array", "sort") {
                "`Array.sort` takes a comparator and sorts a `let mut` array in place, as in \
                 JavaScript: `xs->Array.sort(compare)`, or `xs->Array.toSorted(compare)` for a \
                 new array"
                    .to_string()
            } else if found == 0 && unit_only {
                // R26 (D368): declared `unit => t`, as ReScript writes a
                // function without arguments.
                "its type is `unit => t`, a function of one argument: declare it \
                 `() => t` to call it with none"
                    .to_string()
            } else if found < expected {
                "pass the missing arguments, or write `...` last for partial application"
                    .to_string()
            } else if !labels.is_empty() {
                format!(
                    "its other parameters are labeled: pass {}",
                    and_list(&labels)
                )
            } else {
                "remove the extra arguments".to_string()
            }),
        );
    }

    /// `lhs ?? rhs` (§3, D409): what the `option` holds, or `rhs`.
    fn coalesce(&mut self, op_span: Span, lhs: &Expr, rhs: &Expr, hint: Option<Type>) -> Type {
        let lhs_hint = hint.map(|t| Type::Con(TyCon::Option, vec![t]));
        let lhs_ty = self.maybe_hinted(lhs, lhs_hint.as_ref());
        let inner = match self.subst.represent(&lhs_ty) {
            Type::Con(TyCon::Option, args) => args[0].clone(),
            Type::Var(_) => {
                let inner = self.subst.fresh();
                let option = Type::Con(TyCon::Option, vec![inner.clone()]);
                let origin = Origin::new(op_span, "`??` needs an `option`");
                if self.expect(&lhs_ty, lhs.span, &option, origin) {
                    inner
                } else {
                    Type::Error
                }
            }
            Type::Error => Type::Error,
            Type::Con(TyCon::Result, _) => {
                let help = "`??` would drop the error without a trace: use \
                            `Result.getOr(fallback)` to do that, or `try` to return the error";
                self.report(
                    Diagnostic::error("`??` works on `option`, not `result`", lhs.span)
                        .with_label("this is a `result`")
                        .with_secondary(op_span, "`??` needs an `option`")
                        .with_help(help),
                );
                self.expr(rhs);
                return Type::Error;
            }
            other => {
                let [shown] = self.show(&[&other]).try_into().expect("one");
                self.report(
                    Diagnostic::error("`??` works on `option` values", lhs.span)
                        .with_label(format!("this is `{shown}`"))
                        .with_secondary(op_span, "`??` needs an `option`")
                        .with_help("this always has a value, so it needs no fallback"),
                );
                self.expr(rhs);
                return other;
            }
        };
        let rhs_ty = self.expr_hinted(rhs, &inner);
        let known = !matches!(self.subst.shallow(&inner), Type::Var(_) | Type::Error);
        if known && self.fallback_mismatch(lhs, rhs, &inner, &rhs_ty) {
            return inner;
        }
        let origin = Origin::new(lhs.span, "the fallback stands in for what this holds");
        self.expect(&rhs_ty, rhs.span, &inner, origin);
        inner
    }

    /// The two mistakes of `??` with a help of their own: a fallback that
    /// is an `option` too, and `a ?? 0 > 5`, which is `a ?? (0 > 5)`.
    /// Whether it reported one.
    fn fallback_mismatch(&mut self, lhs: &Expr, rhs: &Expr, inner: &Type, rhs_ty: &Type) -> bool {
        let (want, found) = (self.subst.represent(inner), self.subst.represent(rhs_ty));
        let text = |e: &Expr, other: &str| written(e).unwrap_or_else(|| other.to_string());
        let help = match (&found, &rhs.kind) {
            (Type::Con(TyCon::Option, _), _) if !matches!(want, Type::Con(TyCon::Option, _)) => {
                format!(
                    "this fallback is an `option` too: end with a value, as in `{} ?? {} ?? \
                     value`, or keep an `option` with `Option.orElse`",
                    text(lhs, "a"),
                    text(rhs, "b"),
                )
            }
            (
                Type::Con(TyCon::Bool, _),
                ExprKind::Binary {
                    op,
                    lhs: first,
                    rhs: second,
                    ..
                },
            ) if op.is_comparison()
                && !matches!(want, Type::Con(TyCon::Bool, _))
                && first.span.start == rhs.span.start =>
            {
                format!(
                    "`??` takes the whole comparison as its fallback: write `({} ?? {}) {} {}`",
                    text(lhs, "a"),
                    text(first, "b"),
                    op.as_str(),
                    text(second, "c"),
                )
            }
            _ => return false,
        };
        let [want, found] = self.show(&[&want, &found]).try_into().expect("two");
        self.report(
            Diagnostic::error("mismatched types", rhs.span)
                .with_label(format!("expected `{want}`, found `{found}`"))
                .with_secondary(lhs.span, "the fallback stands in for what this holds")
                .with_help(help),
        );
        true
    }

    /// Operators. Their trait constraints (`Num`, `Eq`, `Ord`) come in
    /// T22; for now both sides just have one type.
    fn binary(&mut self, op: BinaryOp, op_span: Span, lhs: &Expr, rhs: &Expr) -> Type {
        // A bare constructor takes its type from the other side of a
        // comparison (D331 (2)): the left side's, or the right side's when
        // only the left needs one.
        let (lhs_ty, rhs_ty) =
            if op.is_comparison() && self.needs_type(lhs) && !Self::wants_hint(rhs) {
                let rhs_ty = self.expr(rhs);
                (self.expr_hinted(lhs, &rhs_ty), rhs_ty)
            } else {
                let lhs_ty = self.expr(lhs);
                // A plain name ignores the hint, but completion reads it there.
                let named = matches!(rhs.kind, ExprKind::Var(_));
                let rhs_ty = if op.is_comparison() && (Self::wants_hint(rhs) || named) {
                    self.expr_hinted(rhs, &lhs_ty)
                } else {
                    self.expr(rhs)
                };
                (lhs_ty, rhs_ty)
            };
        match op {
            BinaryOp::And | BinaryOp::Or => {
                let text = op.as_str();
                for (ty, side) in [(&lhs_ty, lhs), (&rhs_ty, rhs)] {
                    let origin = Origin::new(op_span, format!("`{text}` works on `bool`"));
                    self.expect(ty, side.span, &Type::bool(), origin);
                }
                Type::bool()
            }
            _ => {
                use Trait::*;
                let traits = match op {
                    BinaryOp::Eq | BinaryOp::NotEq => Traits::of(&[Eq]),
                    BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq => {
                        Traits::of(&[Ord])
                    }
                    BinaryOp::WrappingAdd | BinaryOp::WrappingSub | BinaryOp::WrappingMul => {
                        Traits::of(&[Integer])
                    }
                    _ => Traits::of(&[Num]),
                };
                // One error per operator: a wrong operand type first, then
                // a mismatch between the sides.
                if self.require(&lhs_ty, traits, lhs.span, op.as_str(), op_span, Some(op)) {
                    let origin =
                        Origin::new(lhs.span, "both sides must have the same type as this");
                    self.expect(&rhs_ty, rhs.span, &lhs_ty, origin);
                }
                if op.is_comparison() {
                    Type::bool()
                } else {
                    lhs_ty
                }
            }
        }
    }
}

/// A name, a field of one or a plain literal as it is written, for a help
/// that shows how to write the code.
fn written(expr: &Expr) -> Option<String> {
    Some(match &expr.kind {
        ExprKind::Var(path) => {
            let names: Vec<&str> = path.segments.iter().map(|s| s.text.as_str()).collect();
            names.join(".")
        }
        ExprKind::Field { value, name } => format!("{}.{}", written(value)?, name.text),
        ExprKind::Int { digits, .. } | ExprKind::Float { digits, .. } => digits.clone(),
        ExprKind::Bool(value) => value.to_string(),
        _ => return None,
    })
}

fn int_type(suffix: Option<IntSuffix>) -> TyCon {
    use IntSuffix::*;
    match suffix {
        None => TyCon::Int,
        Some(I8) => TyCon::I8,
        Some(I16) => TyCon::I16,
        Some(I32) => TyCon::I32,
        Some(I64) => TyCon::I64,
        Some(I128) => TyCon::I128,
        Some(U8) => TyCon::U8,
        Some(U16) => TyCon::U16,
        Some(U32) => TyCon::U32,
        Some(U64) => TyCon::U64,
        Some(U128) => TyCon::U128,
    }
}

/// Where the value of `expr` comes from: the last line of a block, so an
/// error points at `"a"` in `{ log(x); "a" }`, not at the whole block.
fn last_value_span(expr: &Expr) -> Span {
    match &expr.kind {
        ExprKind::Block(stmts) => match stmts.last() {
            Some(Stmt {
                kind: StmtKind::Expr(last),
                ..
            }) => last_value_span(last),
            _ => expr.span,
        },
        _ => expr.span,
    }
}

/// Whether a `let` with this value is generalized: a syntactic value in
/// the sense of OCaml's value restriction (D21.8). Functions, literals,
/// names and constructors, and tuples, arrays, records and constructor
/// calls made only of those. Arrays count because Hex data is immutable;
/// `let mut` is never generalized. A template string with `${ }` is not one:
/// it runs code, and a generic value is made again at each use.
fn is_value(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int { .. }
        | ExprKind::Float { .. }
        | ExprKind::String(_)
        | ExprKind::Char(_)
        | ExprKind::Bool(_)
        | ExprKind::Unit
        | ExprKind::Var(_)
        | ExprKind::Constructor(_)
        | ExprKind::Function(_) => true,
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => matches!(operand.kind, ExprKind::Int { .. } | ExprKind::Float { .. }),
        ExprKind::Template(parts) => (parts.iter()).all(|p| matches!(p, TemplatePart::Text(_))),
        ExprKind::Tuple(elements) | ExprKind::Array(elements) => elements.iter().all(is_value),
        ExprKind::Record {
            spread: None,
            fields,
        } => fields.iter().all(|f| f.value.as_ref().is_none_or(is_value)),
        ExprKind::Call { callee, args } => {
            matches!(callee.kind, ExprKind::Constructor(_))
                && args.iter().all(|arg| match &arg.kind {
                    ArgKind::Positional(value) => is_value(value),
                    _ => false,
                })
        }
        _ => false,
    }
}

/// Whether `part` is `ty` or somewhere in it.
fn holds(ty: &Type, part: &Type) -> bool {
    ty == part
        || match ty {
            Type::Con(_, args) | Type::Tuple(args) => args.iter().any(|arg| holds(arg, part)),
            Type::Fun(params, ret) => {
                params.iter().any(|param| holds(&param.ty, part)) || holds(ret, part)
            }
            _ => false,
        }
}

/// The files that `next` leads to from `files`, through others too.
fn reached<'a>(files: &[u32], next: impl Fn(u32) -> Option<&'a BTreeSet<u32>>) -> HashSet<u32> {
    let mut found = HashSet::new();
    let mut open = files.to_vec();
    while let Some(file) = open.pop() {
        for &other in next(file).into_iter().flatten() {
            if found.insert(other) {
                open.push(other);
            }
        }
    }
    found
}

/// The spans of the type names written in `ty`.
fn named_in(ty: &TypeExpr, out: &mut Vec<Span>) {
    match &ty.kind {
        TypeExprKind::Var(_) => {}
        TypeExprKind::Named { path, args } => {
            out.push(path.last().span);
            args.iter().for_each(|a| named_in(a, out));
        }
        TypeExprKind::Tuple(elements) => elements.iter().for_each(|e| named_in(e, out)),
        TypeExprKind::Function { params, ret } => {
            params.iter().for_each(|p| named_in(p, out));
            named_in(ret, out);
        }
    }
}

fn capitalize(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// `a`, `a or b`, `a, b or c`.
fn or_list(items: &[String]) -> String {
    join_list(items, "or")
}

/// `a`, `a and b`, `a, b and c`.
fn and_list(items: &[String]) -> String {
    join_list(items, "and")
}

fn join_list(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}

/// The spans of the type variables written in `ty`.
fn type_vars_in(ty: &TypeExpr, out: &mut Vec<Span>) {
    match &ty.kind {
        TypeExprKind::Var(name) => out.push(name.span),
        TypeExprKind::Named { args, .. } => args.iter().for_each(|a| type_vars_in(a, out)),
        TypeExprKind::Tuple(elements) => elements.iter().for_each(|e| type_vars_in(e, out)),
        TypeExprKind::Function { params, ret } => {
            params.iter().for_each(|p| type_vars_in(p, out));
            type_vars_in(ret, out);
        }
    }
}

/// Whether a flag field may have type `ty`. An optional field (`name?: t`)
/// passes `t` with `optional`; a plain `option<t>` passes the whole type.
/// Whether `decorator` is one of the language, as `@noShow`, never an
/// attribute of a derive (D177).
fn is_language(decorator: &Decorator) -> bool {
    single_decorator(decorator).is_some_and(is_language_decorator)
}

/// The derive named at `span` in the `@deriving(...)` of `decorators`, as
/// written there: `Json`, `Http.Route`, or a name `[modules]` gives.
fn derive_written(decorators: &[Decorator], span: Span) -> String {
    deriving_paths(decorators)
        .find(|path| path.span == span)
        .map(|path| {
            path.segments
                .iter()
                .map(|n| n.text.as_str())
                .collect::<Vec<_>>()
                .join(".")
        })
        .unwrap_or_default()
}

/// The name of a one-segment decorator, such as `noShow`.
fn single_decorator(decorator: &Decorator) -> Option<&str> {
    if decorator.name.segments.len() == 1 {
        Some(decorator.name.segments[0].text.as_str())
    } else {
        None
    }
}

/// `@noShow` and `@noEq` written without arguments (T102).
fn type_opt_outs(decorators: &[Decorator]) -> (bool, bool) {
    (has_bare(decorators, "noShow"), has_bare(decorators, "noEq"))
}

/// Whether `decorators` has `@wanted`, written without arguments.
fn has_bare(decorators: &[Decorator], wanted: &str) -> bool {
    decorators
        .iter()
        .any(|decorator| decorator.args.is_none() && single_decorator(decorator) == Some(wanted))
}

/// The attributes of the language written bare on a type: `@noShow`,
/// `@noEq` (T102) and `@noWildcard` (D267 (v)).
fn is_bare_type_attribute(name: &str) -> bool {
    matches!(name, "noShow" | "noEq" | "noWildcard")
}

/// A literal for the exhaustiveness check.
fn lower_literal(literal: &Literal) -> Option<Pat> {
    let ctor = match &literal.kind {
        LiteralKind::Bool(b) => Ctor::Bool(*b),
        LiteralKind::Int {
            negative,
            digits,
            suffix,
        } => {
            let domain = int_domain(*suffix);
            let key = domain.key(*negative, int_magnitude(digits)??);
            Ctor::Range {
                lo: key,
                hi: key,
                domain,
            }
        }
        LiteralKind::Char(c) => {
            let key = *c as i128;
            Ctor::Range {
                lo: key,
                hi: key,
                domain: Domain::char(),
            }
        }
        LiteralKind::String(s) => Ctor::Str(s.clone()),
        LiteralKind::Float {
            negative,
            digits,
            suffix,
        } => Ctor::Float(float_key(digits, *suffix, *negative)?),
    };
    Some(Pat::Ctor(ctor, Vec::new()))
}

/// The spans of the names a pattern binds.
fn names_in(pattern: &Pattern, out: &mut Vec<Span>) {
    match &pattern.kind {
        PatternKind::Var(name) => out.push(name.span),
        PatternKind::Constructor { args, .. } => {
            args.iter().flatten().for_each(|p| names_in(p, out))
        }
        PatternKind::Tuple(elements) => elements.iter().for_each(|p| names_in(p, out)),
        PatternKind::Record(fields) => {
            for field in fields {
                match &field.pattern {
                    Some(p) => names_in(p, out),
                    None => out.push(field.name.span),
                }
            }
        }
        PatternKind::Array { elements, rest } => {
            elements.iter().for_each(|p| names_in(p, out));
            if let Some(rest) = rest {
                names_in(rest, out);
            }
        }
        PatternKind::As { pattern, name } => {
            names_in(pattern, out);
            out.push(name.span);
        }
        // Later alternatives bind the same definitions as the first.
        PatternKind::Or(alternatives) => {
            if let Some(first) = alternatives.first() {
                names_in(first, out);
            }
        }
        PatternKind::Wildcard
        | PatternKind::Literal(_)
        | PatternKind::Range { .. }
        | PatternKind::Unit => {}
    }
}

/// Whether an `impl` of a trait is for a type that may hold variables.
#[derive(PartialEq, Eq)]
enum ImplFor {
    None,
    /// For some of what it can be.
    Some,
    All,
}

/// The structural `Eq`, `Ord` and `Hash` that a value of type `ty` lacks
/// whatever its variables are, given what each declared type lacks and which
/// have `impl`s (T101). Where an `impl` is for some of `ty` alone, the type
/// that holds it is looked through ([`Subst::conditional`]), which finds what
/// it lacks at each of its types.
fn type_lacks(
    ty: &Type,
    lacks: &HashMap<DefId, Traits>,
    impl_for: &dyn Fn(Trait, DefId, &Type) -> ImplFor,
) -> Traits {
    let all = Traits::of(&[Trait::Eq, Trait::Ord, Trait::Hash]);
    match ty {
        Type::Fun(..) => all,
        Type::Con(TyCon::Named(id), args) => {
            let mut found = lacks.get(id).copied().unwrap_or_default();
            for arg in args {
                found = found.union(type_lacks(arg, lacks, impl_for));
            }
            if impl_for(Trait::Eq, *id, ty) == ImplFor::All {
                // D78: its own Eq, and only the Ord and Hash it implements.
                found = Traits::of(&[Trait::Ord, Trait::Hash]);
            }
            for t in [Trait::Eq, Trait::Ord, Trait::Hash] {
                if impl_for(t, *id, ty) != ImplFor::None {
                    found.remove(t);
                }
            }
            found
        }
        Type::Con(_, args) | Type::Tuple(args) => {
            args.iter().fold(Traits::default(), |found, arg| {
                found.union(type_lacks(arg, lacks, impl_for))
            })
        }
        Type::Var(_) | Type::Error => Traits::default(),
    }
}

/// The declared types named in `ty`.
fn declared_in(ty: &Type, out: &mut Vec<DefId>) {
    match ty {
        Type::Con(con, args) => {
            if let TyCon::Named(id) = con {
                out.push(*id);
            }
            args.iter().for_each(|arg| declared_in(arg, out));
        }
        Type::Tuple(types) => types.iter().for_each(|t| declared_in(t, out)),
        Type::Fun(params, ret) => {
            params.iter().for_each(|p| declared_in(&p.ty, out));
            declared_in(ret, out);
        }
        Type::Var(_) | Type::Error => {}
    }
}

/// `diagnostic` with `help`, and with a quick fix when the help is a name
/// to write instead of the one at `span` (T115).
fn with_suggestion(diagnostic: Diagnostic, span: Span, help: String) -> Diagnostic {
    let diagnostic = match crate::resolve::suggested_name(&help) {
        Some(near) => diagnostic.with_fix(format!("Change to `{near}`"), vec![(span, near)]),
        None => diagnostic,
    };
    diagnostic.with_help(help)
}
