//! Types, unification variables and their substitution.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::Decorator;
use hex_syntax::fast::FastMap;
use hex_syntax::Span;

use crate::resolve::DefId;

/// A unification variable: an index into [`Subst`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TyVar(pub u32);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    Var(TyVar),
    /// A named type with its arguments: `int`, `array<string>`, `shape`.
    Con(TyCon, Vec<Type>),
    /// `(a, b)`, with at least two elements.
    Tuple(Vec<Type>),
    /// `(a, b) => c`, `(~name: string, ~greeting?: string) => string`.
    Fun(Vec<Param>, Box<Type>),
    /// The type of an expression that already has an error. It unifies
    /// with everything, so one mistake gives one message.
    Error,
}

/// A parameter of a function type: positional, or labeled (`~name`),
/// which a call may leave out when it is `optional` (§5, T32).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Param {
    pub label: Option<String>,
    /// Declared with a default (`~greeting="Hello"`) or `=?`.
    pub optional: bool,
    /// The type a caller passes. Inside a function, a `=?` parameter is an
    /// `option` of it.
    pub ty: Type,
}

impl Param {
    pub fn positional(ty: Type) -> Param {
        Param {
            label: None,
            optional: false,
            ty,
        }
    }

    /// The same parameter with `f` applied to its type.
    pub fn map(&self, f: impl FnOnce(&Type) -> Type) -> Param {
        Param {
            label: self.label.clone(),
            optional: self.optional,
            ty: f(&self.ty),
        }
    }
}

/// The positional parameters of `params`.
pub fn positional(params: &[Param]) -> impl Iterator<Item = &Param> {
    params.iter().filter(|p| p.label.is_none())
}

/// Pairs the parameters of two function types: positional ones in order,
/// labeled ones by label. `None` when they differ in number, labels or
/// which are optional.
pub(crate) fn pair_params<'p>(a: &'p [Param], b: &'p [Param]) -> Option<Vec<(&'p Type, &'p Type)>> {
    if a.len() != b.len() {
        return None;
    }
    let mut pairs: Vec<(&Type, &Type)> = positional(a)
        .map(|p| &p.ty)
        .zip(positional(b).map(|p| &p.ty))
        .collect();
    if pairs.len() != positional(a).count() || pairs.len() != positional(b).count() {
        return None;
    }
    for p in a.iter().filter(|p| p.label.is_some()) {
        let q = b.iter().find(|q| q.label == p.label)?;
        if q.optional != p.optional {
            return None;
        }
        pairs.push((&p.ty, &q.ty));
    }
    Some(pairs)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TyCon {
    Int,
    I8,
    I16,
    I32,
    I64,
    I128,
    U8,
    U16,
    U32,
    U64,
    U128,
    Float,
    F32,
    Bool,
    Char,
    String,
    /// An immutable byte buffer (`bytes`, D90).
    Bytes,
    Unit,
    Array,
    Option,
    Result,
    /// A type declared in Hex: a user type, or one of the stdlib such as
    /// `Fs.fsError` (its name comes from the resolver).
    Named(DefId),
}

impl TyCon {
    /// The built-in type spelled `name`, and how many arguments it takes.
    pub fn builtin(name: &str) -> Option<(TyCon, usize)> {
        use TyCon::*;
        Some(match name {
            "int" => (Int, 0),
            "i8" => (I8, 0),
            "i16" => (I16, 0),
            "i32" => (I32, 0),
            "i64" => (I64, 0),
            "i128" => (I128, 0),
            "u8" => (U8, 0),
            "u16" => (U16, 0),
            "u32" => (U32, 0),
            "u64" => (U64, 0),
            "u128" => (U128, 0),
            "float" => (Float, 0),
            "f32" => (F32, 0),
            "bool" => (Bool, 0),
            "char" => (Char, 0),
            "string" => (String, 0),
            "bytes" => (Bytes, 0),
            "unit" => (Unit, 0),
            "array" => (Array, 1),
            "option" => (Option, 1),
            "result" => (Result, 2),
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        use TyCon::*;
        match self {
            Int => "int",
            I8 => "i8",
            I16 => "i16",
            I32 => "i32",
            I64 => "i64",
            I128 => "i128",
            U8 => "u8",
            U16 => "u16",
            U32 => "u32",
            U64 => "u64",
            U128 => "u128",
            Float => "float",
            F32 => "f32",
            Bool => "bool",
            Char => "char",
            String => "string",
            Bytes => "bytes",
            Unit => "unit",
            Array => "array",
            Option => "option",
            Result => "result",
            Named(_) => "<named>",
        }
    }
}

impl TyCon {
    pub fn is_integer(self) -> bool {
        use TyCon::*;
        matches!(
            self,
            Int | I8 | I16 | I32 | I64 | I128 | U8 | U16 | U32 | U64 | U128
        )
    }

    pub fn is_float(self) -> bool {
        matches!(self, TyCon::Float | TyCon::F32)
    }
}

impl Type {
    pub fn con(con: TyCon) -> Type {
        Type::Con(con, Vec::new())
    }

    pub fn unit() -> Type {
        Type::con(TyCon::Unit)
    }

    pub fn bool() -> Type {
        Type::con(TyCon::Bool)
    }
}

/// A built-in trait a type variable can be required to implement (§8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trait {
    Eq,
    Ord,
    Hash,
    Show,
    Num,
    /// The integer types, for the wrapping operators `+%`, `-%` and `*%`.
    /// It cannot be written in `where`, so a generic function cannot use it.
    Integer,
}

impl Trait {
    const ALL: [Trait; 6] = [
        Trait::Eq,
        Trait::Ord,
        Trait::Hash,
        Trait::Show,
        Trait::Num,
        Trait::Integer,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Trait::Eq => "Eq",
            Trait::Ord => "Ord",
            Trait::Hash => "Hash",
            Trait::Show => "Show",
            Trait::Num => "Num",
            Trait::Integer => "integer",
        }
    }

    /// The trait `where` spells `name`.
    pub fn from_name(name: &str) -> Option<Trait> {
        Trait::ALL
            .into_iter()
            .find(|t| *t != Trait::Integer && t.name() == name)
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }

    /// Whether a compound type has this trait when its parts do.
    pub fn structural(self) -> bool {
        matches!(self, Trait::Eq | Trait::Ord | Trait::Hash | Trait::Show)
    }
}

/// A set of traits, closed under `Ord` implying `Eq` and `integer`
/// implying `Num`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Traits(u8);

impl Traits {
    pub fn of(traits: &[Trait]) -> Traits {
        let mut set = Traits::default();
        for t in traits {
            set.insert(*t);
        }
        set
    }

    pub fn insert(&mut self, t: Trait) {
        self.0 |= t.bit();
        match t {
            Trait::Ord => self.0 |= Trait::Eq.bit(),
            Trait::Integer => self.0 |= Trait::Num.bit(),
            _ => {}
        }
    }

    /// These traits without those in `other`.
    pub fn without(self, other: Traits) -> Traits {
        Traits(self.0 & !other.0)
    }

    /// Takes `t` out, leaving the traits it implies.
    pub fn remove(&mut self, t: Trait) {
        self.0 &= !t.bit();
    }

    pub fn contains(self, t: Trait) -> bool {
        self.0 & t.bit() != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn union(self, other: Traits) -> Traits {
        Traits(self.0 | other.0)
    }

    pub fn iter(self) -> impl Iterator<Item = Trait> {
        Trait::ALL.into_iter().filter(move |t| self.contains(*t))
    }

    /// The traits as written in `where`: without those implied by others.
    pub fn minimal(self) -> impl Iterator<Item = Trait> {
        self.iter().filter(move |t| match t {
            Trait::Eq => !self.contains(Trait::Ord),
            Trait::Num => !self.contains(Trait::Integer),
            _ => true,
        })
    }
}

/// The first trait of `wanted` that `has` lacks, preferring the ones
/// asked for over those they imply: `<` on a function lacks `Ord`, not `Eq`.
fn first_missing(wanted: Traits, has: Traits) -> Option<Trait> {
    wanted
        .minimal()
        .chain(wanted.iter())
        .find(|t| !has.contains(*t))
}

/// The traits a built-in or declared type has, not counting its arguments.
pub(crate) fn con_traits(con: TyCon) -> Traits {
    use Trait::*;
    use TyCon::*;
    match con {
        Int | I8 | I16 | I32 | I64 | I128 | U8 | U16 | U32 | U64 | U128 => {
            Traits::of(&[Ord, Hash, Show, Integer])
        }
        Float | F32 => Traits::of(&[Ord, Hash, Show, Num]),
        // Declared types get the automatic traits structurally (§8).
        // `@noEq` removes Eq, Ord and Hash (T102); `@noShow` only changes
        // how Show prints the type.
        Bool | Char | String | Bytes | Unit | Array | Option | Result | Named(_) => {
            Traits::of(&[Ord, Hash, Show])
        }
    }
}

/// The JSON key of one field of a record with `@deriving(Json)` (T413).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonField {
    /// The field's name in Hex.
    pub name: String,
    /// Its key in JSON, after `@Json.case` and `@Json.key`.
    pub key: String,
    /// `@Json.skip`: never written, and read as `None`.
    pub skip: bool,
}

/// A field of a record with `@deriving(Sql)` (T132).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SqlField {
    /// The field's name in Hex.
    pub name: String,
    /// Its column, after `@Sql.case` and `@Sql.column`.
    pub column: String,
}

/// Whether `ty` holds a function: directly, inside its arguments, or
/// through a declared type in `incomparable`.
pub fn holds_function(ty: &Type, incomparable: &HashSet<DefId>) -> bool {
    match ty {
        Type::Fun(..) => true,
        Type::Con(con, args) => {
            matches!(con, TyCon::Named(id) if incomparable.contains(id))
                || args.iter().any(|arg| holds_function(arg, incomparable))
        }
        Type::Tuple(elements) => elements.iter().any(|t| holds_function(t, incomparable)),
        Type::Var(_) | Type::Error => false,
    }
}

/// Whether `ty` is a `@noEq` type, or holds one, directly or through its
/// arguments (T102). `no_eq` is the set built like [`holds_function`].
pub fn holds_no_eq(ty: &Type, no_eq: &HashSet<DefId>) -> bool {
    match ty {
        Type::Con(TyCon::Named(id), args) => {
            no_eq.contains(id) || args.iter().any(|arg| holds_no_eq(arg, no_eq))
        }
        Type::Con(_, args) => args.iter().any(|arg| holds_no_eq(arg, no_eq)),
        Type::Tuple(elements) => elements.iter().any(|element| holds_no_eq(element, no_eq)),
        Type::Fun(..) | Type::Var(_) | Type::Error => false,
    }
}

/// A type with variables to replace by fresh ones at each use, such as
/// `'a => option<'a>` for `Some`, and the traits those variables need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scheme {
    pub vars: Vec<TyVar>,
    pub bounds: Vec<(TyVar, Traits)>,
    /// The traits declared in the program that variables need, with the
    /// traits' type arguments (T100).
    pub declared: Vec<(TyVar, DefId, Vec<Type>)>,
    pub ty: Type,
}

impl Scheme {
    pub fn mono(ty: Type) -> Scheme {
        Scheme {
            vars: Vec::new(),
            bounds: Vec::new(),
            declared: Vec::new(),
            ty,
        }
    }
}

/// A type declared with `type`. Its parameters are variables that only
/// appear here and are replaced by the arguments at each use.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeDecl {
    pub name: String,
    pub params: Vec<TyVar>,
    pub body: DeclBody,
    /// Declared `opaque`: outside its file, an alias is a new type and a
    /// record's fields are private (§9, D29).
    pub opaque: bool,
    /// `@noShow`: Show prints this type as `<hidden>`, including inside
    /// another value (T102). An `impl Show` replaces that text.
    pub no_show: bool,
    /// `@noEq`: Eq, Ord and Hash are not derived (T102). An `impl` can
    /// give them back. A transparent alias cannot carry this: it is not
    /// a type of its own.
    pub no_eq: bool,
    /// `@noWildcard`, only on a variant: outside test files, no `_` in a
    /// `switch` arm may stand for a value of this type (D267 (v)).
    pub no_wildcard: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DeclBody {
    /// Another name for a type, expanded where it is used.
    Alias(Type),
    Record(Vec<FieldType>),
    Variant(Vec<CtorType>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldType {
    pub name: String,
    /// Where the field is declared; for a field copied by a type spread,
    /// in the type it comes from (D28).
    pub span: Span,
    pub mutable: bool,
    /// `age?: int`: can be left out, and is read as `option<int>`.
    pub optional: bool,
    pub ty: Type,
    /// Field attributes such as `@Json.key("id")`, which a type spread
    /// copies too.
    pub attributes: Vec<Decorator>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CtorType {
    pub name: String,
    pub id: DefId,
    pub payload: CtorPayload,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CtorPayload {
    None,
    Tuple(Vec<Type>),
    /// An inline record, declared as its own record type under the
    /// constructor's id, with the variant's parameters.
    Record,
}

/// The flag name of a record field: `maxConn` becomes `max-conn` (D48).
/// One field of a record with `@deriving(Flag)`, after its attributes
/// (D126, T140).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagField {
    /// The field's name in Hex.
    pub name: String,
    /// The flag after `--`: the name in kebab case, or `@Flag.name`.
    pub flag: String,
    /// `@Flag.short("p")`: the flag after `-`.
    pub short: Option<String>,
    /// `@Flag.help("...")`.
    pub help: String,
    /// `@Flag.rest`: the arguments that are not flags.
    pub rest: bool,
}

pub fn flag_name(field: &str) -> String {
    let mut out = String::new();
    for (i, c) in field.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

impl TypeDecl {
    /// The types of what a value of this type holds, in its parameters.
    pub fn holds(&self) -> Vec<Type> {
        match &self.body {
            DeclBody::Alias(ty) => vec![ty.clone()],
            DeclBody::Record(fields) => fields.iter().map(|f| f.ty.clone()).collect(),
            DeclBody::Variant(ctors) => (ctors.iter())
                .flat_map(|ctor| match &ctor.payload {
                    CtorPayload::None => Vec::new(),
                    CtorPayload::Tuple(types) => types.clone(),
                    CtorPayload::Record => {
                        let args = self.params.iter().map(|v| Type::Var(*v)).collect();
                        vec![Type::Con(TyCon::Named(ctor.id), args)]
                    }
                })
                .collect(),
        }
    }

    /// The arguments in place of the parameters.
    pub fn args_map(&self, args: &[Type]) -> HashMap<TyVar, Type> {
        self.params
            .iter()
            .copied()
            .zip(args.iter().cloned())
            .collect()
    }
}

/// Why two types do not unify.
pub enum Mismatch {
    /// Different types.
    Types,
    /// A variable would contain itself, as in `x => x(x)`.
    Infinite,
    /// A type variable from an annotation (D5), such as `'a`, would have to
    /// be `other`: a concrete type, or another annotation variable.
    Rigid { var: TyVar, other: Type },
    /// `ty` does not implement `missing`. For an annotation variable, its
    /// `where` clause does not list it.
    Trait { ty: Type, missing: Trait },
    /// No `impl` of the declared trait `missing` covers `ty`; for an
    /// annotation variable, its `where` clause does not list it (T100).
    Declared { ty: Type, missing: DefId },
    /// More than one `impl` of `missing` could cover `ty`, which inference
    /// left partly open.
    Ambiguous { ty: Type, missing: DefId },
    /// `ty` implements `of` with the arguments `known`, and not with `args`,
    /// which the code needs.
    Args {
        ty: Type,
        of: DefId,
        known: Vec<Type>,
        args: Vec<Type>,
    },
}

/// An `impl` of a declared trait as unification sees it (T100): the type
/// it is for, generic in the `impl`'s variables with their bounds.
#[derive(Clone, Debug)]
pub struct ImplHead {
    pub trait_def: DefId,
    pub scheme: Scheme,
    /// The trait's type arguments, in the scheme's variables.
    pub args: Vec<Type>,
    /// Where the `impl` is in [`crate::Checked::impls`].
    pub record: usize,
}

/// Whether code is made at the type arguments `args`: not when they are
/// nested deeper, or have more parts, than any program writes, as in
/// `type rec nest<'a> = Flat('a) | Nest(nest<('a, 'a)>)`, where the code
/// for a type needs the code for a larger one, and so on without end.
pub fn code_fits(args: &[Type]) -> bool {
    const DEPTH: usize = 64;
    const PARTS: usize = 10_000;
    fn fits(ty: &Type, depth: usize, parts: &mut usize) -> bool {
        if depth == 0 || *parts == 0 {
            return false;
        }
        *parts -= 1;
        let mut fit = |ty: &Type| fits(ty, depth - 1, parts);
        match ty {
            Type::Con(_, args) | Type::Tuple(args) => args.iter().all(fit),
            Type::Fun(params, ret) => params.iter().all(|p| fit(&p.ty)) && fit(ret),
            Type::Var(_) | Type::Error => true,
        }
    }
    let mut parts = PARTS;
    args.iter().all(|ty| fits(ty, DEPTH, &mut parts))
}

/// Whether some types are at once the left and the right one of each of
/// `pairs`: two `impl`s of one trait for them would overlap (§8). A variable
/// is any type, and the same one everywhere on its side; the variables of
/// the two sides are apart, also where they have one id.
pub fn overlap<'t>(pairs: impl IntoIterator<Item = (&'t Type, &'t Type)>) -> bool {
    let mut meeting = Meeting::default();
    pairs.into_iter().all(|(a, b)| meeting.meet(a, b))
}

/// A type with the side it is from, which its variables belong to.
type Sided<'t> = (Side, &'t Type);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    Left,
    Right,
}

/// What the variables of two sides stand for so far, for [`overlap`].
#[derive(Default)]
struct Meeting<'t> {
    known: HashMap<(Side, TyVar), Sided<'t>>,
    /// The `opaque` aliases to see through where one side has two types for
    /// one variable: the exact answer is [`Subst::unify`]'s.
    transparent: Option<&'t Transparent>,
}

impl<'t> Meeting<'t> {
    fn meet(&mut self, left: &'t Type, right: &'t Type) -> bool {
        self.unify((Side::Left, left), (Side::Right, right))
    }

    fn unify(&mut self, a: Sided<'t>, b: Sided<'t>) -> bool {
        let (a, b) = (self.shallow(a), self.shallow(b));
        match (a.1, b.1) {
            (Type::Error, _) | (_, Type::Error) => true,
            (Type::Var(x), Type::Var(y)) if (a.0, x) == (b.0, y) => true,
            (Type::Var(var), _) => self.bind((a.0, *var), b),
            (_, Type::Var(var)) => self.bind((b.0, *var), a),
            (Type::Con(x, xs), Type::Con(y, ys)) if x == y => self.all((a.0, xs), (b.0, ys)),
            (Type::Tuple(xs), Type::Tuple(ys)) => self.all((a.0, xs), (b.0, ys)),
            (Type::Fun(xs, x), Type::Fun(ys, y)) => {
                pair_params(xs, ys).is_some_and(|pairs| {
                    (pairs.into_iter()).all(|(x, y)| self.unify((a.0, x), (b.0, y)))
                }) && self.unify((a.0, x), (b.0, y))
            }
            // Two types for one variable, which are one where an `opaque`
            // alias is seen through.
            (x, y) => match (a.0 == b.0, self.body(x), self.body(y)) {
                (false, ..) | (_, None, None) => false,
                (_, Some(Some(x)), _) => self.unify((a.0, x), b),
                (_, _, Some(Some(y))) => self.unify(a, (b.0, y)),
                // One with parameters: [`Subst::unify`] has the answer.
                _ => true,
            },
        }
    }

    fn all(&mut self, (a, xs): (Side, &'t [Type]), (b, ys): (Side, &'t [Type])) -> bool {
        xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| self.unify((a, x), (b, y)))
    }

    /// Follows the variables that stand for a type.
    fn shallow(&self, mut ty: Sided<'t>) -> Sided<'t> {
        while let Type::Var(var) = ty.1 {
            match self.known.get(&(ty.0, *var)) {
                Some(known) => ty = *known,
                None => break,
            }
        }
        ty
    }

    /// No type holds itself: `'a` is not `box<'a>`.
    fn bind(&mut self, var: (Side, TyVar), ty: Sided<'t>) -> bool {
        if self.occurs(var, ty) {
            return false;
        }
        self.known.insert(var, ty);
        true
    }

    fn occurs(&self, var: (Side, TyVar), ty: Sided<'t>) -> bool {
        let (side, ty) = self.shallow(ty);
        let within = |ty: &'t Type| self.occurs(var, (side, ty));
        match ty {
            Type::Var(other) => (side, *other) == var,
            Type::Con(_, args) | Type::Tuple(args) => args.iter().any(within),
            Type::Fun(params, ret) => params.iter().any(|p| within(&p.ty)) || within(ret),
            Type::Error => false,
        }
    }

    /// What `ty`, an `opaque` alias that is seen through, stands for, when it
    /// has no parameters.
    fn body(&self, ty: &Type) -> Option<Option<&'t Type>> {
        let Type::Con(con, _) = ty else {
            return None;
        };
        let (params, body) = self.transparent?.get(con)?;
        Some(params.is_empty().then_some(body))
    }
}

/// Whether `ty` is `general` with a type in place of each of its variables,
/// the same one everywhere, which `map` gets.
pub fn covers<'t>(general: &Type, ty: &'t Type, map: &mut HashMap<TyVar, &'t Type>) -> bool {
    let mut all = |xs: &[Type], ys: &'t [Type]| {
        xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| covers(x, y, map))
    };
    match (general, ty) {
        (Type::Var(var), _) => *map.entry(*var).or_insert(ty) == ty,
        (Type::Error, _) | (_, Type::Error) => true,
        (Type::Con(x, xs), Type::Con(y, ys)) => x == y && all(xs, ys),
        (Type::Tuple(xs), Type::Tuple(ys)) => all(xs, ys),
        (Type::Fun(ps, r), Type::Fun(qs, s)) => {
            ps.len() == qs.len()
                && (ps.iter().zip(qs)).all(|(p, q)| covers(&p.ty, &q.ty, map))
                && covers(r, s, map)
        }
        _ => false,
    }
}

/// The most `impl`s of declared traits that ask for each other, as those
/// for a type nested that deep do: twice as deep as code is made for
/// ([`code_fits`]).
const MOST_ASKING: usize = 128;

/// What [`Subst::through_body`] is doing.
#[derive(Clone, Default)]
struct Look {
    /// The types it has looked through.
    looked: HashSet<(DefId, Vec<Type>, u8)>,
    /// Whether it is looking, and what it has still to look at, the next
    /// one last.
    looking: bool,
    to_look: Vec<(Type, Traits)>,
    /// Whether it is for a guess ([`Subst::instantiate_impls`]), within
    /// another that goes on with what this one has looked through.
    guess: bool,
}

/// What [`Subst`] knows about one variable.
#[derive(Clone)]
struct VarInfo {
    binding: Option<Type>,
    /// How many `let`s deep the variable was made. A `let` generalizes the
    /// unbound variables deeper than itself; binding a variable to a type
    /// lowers the levels inside that type to its own.
    level: u32,
    /// The name of a variable written in an annotation, such as `'a`. It
    /// stands for one type the caller chooses, so it never binds (D5).
    rigid: Option<String>,
    /// What the variable must implement; for an annotation variable, what
    /// its `where` clause says it implements.
    traits: Traits,
    /// The code that first required a trait, for an error when the type
    /// is never found (D21.9).
    origin: Option<Span>,
    /// The traits declared in the program it must implement, with their
    /// type arguments (T100). One type has one `impl` of a trait (§8), so
    /// the type decides the arguments.
    declared: Vec<(DefId, Vec<Type>)>,
}

/// `opaque` aliases, with their parameters and body.
pub(crate) type Transparent = HashMap<TyCon, (Vec<TyVar>, Type)>;

/// The bindings of unification variables (a union-find with the
/// representative's type stored at each root), and the current `let` level.
#[derive(Clone, Default)]
pub struct Subst {
    vars: Vec<VarInfo>,
    level: u32,
    /// The `opaque` aliases of the file being checked, with their parameters
    /// and body: there, and only there, they match their representation
    /// (D29).
    pub transparent: Transparent,
    /// Whether those are types of their own for now, as they are in every
    /// other file: none is unified with what it stands for. What is asked of
    /// one is asked of that too all the same, as an operator on it is that
    /// type's ([`Subst::stands_for`]).
    pub apart: bool,
    /// Declared types that hold a function somewhere in their body. Like a
    /// function they can be shown, but never compared or hashed (§8).
    pub incomparable: HashSet<DefId>,
    /// Types with `@noEq`, and types whose body holds one (T102). They
    /// have Show, and no structural Eq, Ord or Hash.
    pub no_eq: HashSet<DefId>,
    /// The structural `Eq`, `Ord` and `Hash` each declared type lacks,
    /// through its fields, with the `impl`s of the types it holds counted
    /// (T101, T102, D78). What decides; `incomparable` and `no_eq` only
    /// explain.
    pub lacks: HashMap<DefId, Traits>,
    /// The `impl`s of declared traits checked so far (T100).
    pub impls: Vec<ImplHead>,
    /// The `impl`s of the built-in traits `Eq`, `Ord`, `Hash`, `Show` and
    /// `Num` (T101): the type each is for, generic in the `impl`'s
    /// variables with their bounds. One replaces the structural trait.
    pub builtin_impls: Vec<(Trait, Scheme)>,
    /// The declared types with an `impl` of a built-in trait that is not for
    /// all of them, as `impl Eq for box<'a> where 'a: Num`, and those whose
    /// body holds one: the structural trait of such a type needs that
    /// `impl` for what it holds, so its body is looked through.
    pub conditional: HashMap<DefId, Held>,
    /// The types whose values are laid out by the `Hash` and `Eq` of some of
    /// their arguments, and how each argument is a key: the first of `Map.t`
    /// and of `Set.t`, and those that a declared type has as a key in what
    /// it holds. A map of an `opaque` alias is one of what the alias stands
    /// for, in the alias's file, only where the two hash alike.
    hashed: HashMap<DefId, Vec<Key>>,
    /// The same for the declared traits: whether the type that has the trait
    /// is a key in what its operations take or give, and each argument.
    hashed_by: HashMap<DefId, (Key, Vec<Key>)>,
    /// The types with an `impl` of `Eq` or `Hash` of their own. An `opaque`
    /// alias in it hashes in its own way, and one that is not hashes as what
    /// it stands for.
    own_hash: HashSet<DefId>,
    /// The types with a value that such an `impl` may see a part of: those
    /// of [`Subst::own_hash`] and all that hold one. The code of an `impl`
    /// can tell an alias from what it stands for in more ways than by their
    /// `impl`s (by the text of a `@noShow` type, or the name a derive
    /// reads), and may be for one of the two alone, so in a key of such a
    /// type they are two types.
    looks_inside: HashSet<DefId>,
    /// Where [`Subst::unify`] is.
    key: Key,
    look: Look,
    /// How many `impl`s of declared traits [`Subst::require_declared`] is
    /// in, each for what the one before asks.
    asking: usize,
    /// How many times it is inside an `impl` that was taken for all of a
    /// type it is only for some of, and how many of these the outermost has
    /// led to.
    narrowing: usize,
    steps: usize,
    /// While a [`Snapshot`] is open, each variable as it was before a
    /// change, to put back on [`Subst::rollback`].
    journal: Vec<(u32, VarInfo)>,
    /// How many snapshots are open.
    open: u32,
}

/// Whether a type is where the `Hash` and `Eq` of it lay out a value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    #[default]
    No,
    /// The key of a `Map` or `Set`, or a part of one that is hashed and
    /// compared as what it is.
    Structural,
    /// A part of a key that an `impl` of `Eq` or `Hash` may look at.
    Seen,
}

/// What a declared type holds, for [`Subst::conditional`].
#[derive(Clone, Debug)]
pub struct Held {
    pub params: Vec<TyVar>,
    pub types: Vec<Type>,
    /// `@noShow`: what it holds is not shown.
    pub no_show: bool,
}

/// What [`Subst::rollback`] puts back: a trial unification that is undone
/// costs what it changed, not a copy of every variable.
#[must_use]
pub struct Snapshot {
    vars: usize,
    journal: usize,
    level: u32,
}

impl VarInfo {
    fn new(level: u32, rigid: Option<String>) -> VarInfo {
        VarInfo {
            binding: None,
            level,
            rigid,
            traits: Traits::default(),
            origin: None,
            declared: Vec::new(),
        }
    }
}

impl Subst {
    /// `ty` with the transparent `opaque` aliases of this file expanded
    /// (D29). Outside that file an alias stays a type of its own.
    pub fn represent(&mut self, ty: &Type) -> Type {
        let mut ty = self.shallow(ty);
        while let Some(body) = self.unfold(&ty) {
            ty = self.shallow(&body);
        }
        ty
    }

    /// Whether `ty` is a named type whose Eq, Ord and Hash were removed
    /// by `@noEq`, directly or because it holds such a type (T102).
    pub(crate) fn no_eq_type(&self, ty: &Type) -> bool {
        matches!(ty, Type::Con(TyCon::Named(id), _) if self.no_eq.contains(id))
    }

    /// The representation of `ty` if it is an `opaque` alias that is
    /// transparent here, and not a type of its own for now
    /// ([`Subst::apart`]).
    pub(crate) fn unfold(&self, ty: &Type) -> Option<Type> {
        (!self.apart).then(|| self.stands_for(ty))?
    }

    /// The representation of `ty` if it is an `opaque` alias of this file.
    pub(crate) fn stands_for(&self, ty: &Type) -> Option<Type> {
        let Type::Con(con, args) = ty else {
            return None;
        };
        let (params, body) = self.transparent.get(con)?;
        let map = params.iter().copied().zip(args.iter().cloned()).collect();
        Some(substitute(body, &map))
    }

    pub fn fresh(&mut self) -> Type {
        self.new_var(self.level, None)
    }

    /// [`Subst::fresh`], as if made at `level`.
    pub fn fresh_at(&mut self, level: u32) -> Type {
        self.new_var(level, None)
    }

    /// A variable for `'name` in an annotation, generalized by the `let` at
    /// `level`.
    pub fn fresh_rigid(&mut self, name: &str, level: u32) -> Type {
        self.new_var(level, Some(name.to_string()))
    }

    /// A variable to change, saved first while a snapshot is open.
    fn var_mut(&mut self, index: usize) -> &mut VarInfo {
        if self.open > 0 {
            self.journal.push((index as u32, self.vars[index].clone()));
        }
        &mut self.vars[index]
    }

    /// Starts a trial: [`Subst::rollback`] undoes what changes from here,
    /// [`Subst::commit`] keeps it.
    pub fn snapshot(&mut self) -> Snapshot {
        self.open += 1;
        Snapshot {
            vars: self.vars.len(),
            journal: self.journal.len(),
            level: self.level,
        }
    }

    /// Undoes what changed since `snapshot`.
    pub fn rollback(&mut self, snapshot: Snapshot) {
        while self.journal.len() > snapshot.journal {
            let (index, info) = self.journal.pop().expect("longer than the snapshot");
            if let Some(slot) = self.vars.get_mut(index as usize) {
                *slot = info;
            }
        }
        // A number is not given twice: a type that comes out of a trial with
        // a variable made in it does not name the next one that is made.
        self.level = snapshot.level;
        for info in &mut self.vars[snapshot.vars..] {
            *info = VarInfo::new(snapshot.level, None);
        }
        self.close();
    }

    /// Keeps what changed since `snapshot`.
    pub fn commit(&mut self, snapshot: Snapshot) {
        let Snapshot { .. } = snapshot;
        self.close();
    }

    fn close(&mut self) {
        self.open -= 1;
        if self.open == 0 {
            self.journal.clear();
        }
    }

    fn new_var(&mut self, level: u32, rigid: Option<String>) -> Type {
        let var = TyVar(self.vars.len() as u32);
        self.vars.push(VarInfo::new(level, rigid));
        Type::Var(var)
    }

    /// Starts the value of a `let`: variables made from here on can be
    /// generalized when [`Subst::leave`] is called.
    pub fn enter(&mut self) {
        self.level += 1;
    }

    pub fn leave(&mut self) {
        self.level -= 1;
    }

    pub fn level(&self) -> u32 {
        self.level
    }

    /// The level of `var`: lower than where it was made once a variable
    /// made outside that level is bound to a type that holds it.
    pub fn level_of(&self, var: TyVar) -> u32 {
        self.vars[var.0 as usize].level
    }

    /// The names of the annotation variables, for [`Printer::with_names`].
    pub fn rigid_names(&self) -> impl Iterator<Item = (TyVar, String)> + '_ {
        self.vars.iter().enumerate().filter_map(|(i, info)| {
            info.rigid
                .as_ref()
                .map(|name| (TyVar(i as u32), name.clone()))
        })
    }

    pub fn is_rigid(&self, var: TyVar) -> bool {
        self.vars[var.0 as usize].rigid.is_some()
    }

    pub fn set_traits(&mut self, var: TyVar, traits: Traits) {
        self.var_mut(var.0 as usize).traits = traits;
    }

    /// Records a `where` bound on an annotation variable.
    pub fn add_bound(&mut self, var: TyVar, t: Trait) {
        self.var_mut(var.0 as usize).traits.insert(t);
    }

    pub fn traits(&self, var: TyVar) -> Traits {
        self.vars[var.0 as usize].traits
    }

    /// Whether what is asked of `var` gives it the built-in trait `t`.
    pub fn has(&self, var: TyVar, t: Trait) -> bool {
        first_missing(Traits::of(&[t]), self.traits(var)).is_none()
    }

    /// Records that the annotation variable `var` implements the declared
    /// trait `t`, as its `where` says (T100).
    pub fn add_declared(&mut self, var: TyVar, t: DefId, args: Vec<Type>) {
        let declared = &mut self.var_mut(var.0 as usize).declared;
        if !declared.iter().any(|(d, _)| *d == t) {
            declared.push((t, args));
        }
    }

    /// The declared traits `var` must implement (T100).
    pub fn declared(&self, var: TyVar) -> &[(DefId, Vec<Type>)] {
        &self.vars[var.0 as usize].declared
    }

    /// Whether the `impl` `head` can be the one for `ty` with the trait's
    /// arguments `args`, by what is known of them: a variable still to be
    /// found is any type.
    pub fn can_be_for(&self, head: &ImplHead, ty: &Type, args: &[Type]) -> bool {
        let mut meeting = Meeting {
            transparent: (!self.apart).then_some(&self.transparent),
            ..Meeting::default()
        };
        meeting.meet(&head.scheme.ty, ty)
            && (head.args.iter().zip(args)).all(|(a, b)| meeting.meet(a, b))
    }

    /// Requires `ty` to implement the declared trait `missing` (T100). A
    /// variable remembers it; an annotation variable must list it in its
    /// `where`; another type needs the one `impl` that covers it, whose
    /// variables then get that `impl`'s bounds.
    pub fn require_declared(
        &mut self,
        ty: &Type,
        missing: DefId,
        args: &[Type],
        origin: Option<Span>,
    ) -> Result<(), Mismatch> {
        let ty = self.shallow(ty);
        match &ty {
            Type::Error => Ok(()),
            Type::Var(var) => {
                let info = self.var_mut(var.0 as usize);
                if let Some((_, known)) = info.declared.iter().find(|(d, _)| *d == missing) {
                    let known = known.clone();
                    return self.unify_args(&ty, missing, &known, args);
                }
                if info.rigid.is_some() {
                    return Err(Mismatch::Declared { ty, missing });
                }
                info.declared.push((missing, args.to_vec()));
                if info.origin.is_none() {
                    info.origin = origin;
                }
                let level = info.level;
                args.iter().for_each(|arg| self.lower(arg, level));
                Ok(())
            }
            _ => {
                let resolved = self.resolve(&ty);
                let mut covering: Vec<ImplHead> = (self.impls.iter())
                    .filter(|head| {
                        head.trait_def == missing && self.can_be_for(head, &resolved, &[])
                    })
                    .cloned()
                    .collect();
                // `From` has an `impl` for each type it converts (T101):
                // the arguments choose.
                if covering.len() > 1 {
                    let args: Vec<Type> = args.iter().map(|a| self.resolve(a)).collect();
                    covering.retain(|head| self.can_be_for(head, &resolved, &args));
                }
                let head = match covering.as_slice() {
                    [] => return Err(Mismatch::Declared { ty, missing }),
                    [head] => head.clone(),
                    _ => return Err(Mismatch::Ambiguous { ty, missing }),
                };
                // One `impl` that asks for what another gives, and so on
                // without end, is for no type.
                if self.asking == MOST_ASKING {
                    return Err(Mismatch::Declared { ty, missing });
                }
                self.asking += 1;
                let (instance, known) = self.instantiate_head(&head, origin);
                let before = std::mem::take(&mut self.key);
                let key = (self.hashed_by.get(&missing)).map_or(Key::No, |(key, _)| *key);
                let result = self
                    .unify_at(key, &instance, &ty)
                    .and_then(|()| self.unify_args(&ty, missing, &known, args));
                self.key = before;
                self.asking -= 1;
                result
            }
        }
    }

    /// The type and trait arguments of `head`, with fresh variables that
    /// have its bounds.
    pub fn instantiate_head(&mut self, head: &ImplHead, origin: Option<Span>) -> (Type, Vec<Type>) {
        let fresh = self.fresh_map(&head.scheme, origin);
        let args = head.args.iter().map(|a| substitute(a, &fresh)).collect();
        (substitute(&head.scheme.ty, &fresh), args)
    }

    /// Makes `args` the arguments `known` of the trait `of`, as `ty`
    /// implements it.
    fn unify_args(
        &mut self,
        ty: &Type,
        of: DefId,
        known: &[Type],
        args: &[Type],
    ) -> Result<(), Mismatch> {
        for (i, (x, y)) in known.iter().zip(args).enumerate() {
            let key = (self.hashed_by.get(&of)).map_or(Key::No, |(_, keys)| keys[i]);
            self.unify_at(key, x, y)
                .map_err(|mismatch| match mismatch {
                    // As they are now: a variable that was to be `ty` is
                    // `Error` after this.
                    Mismatch::Types => Mismatch::Args {
                        ty: ty.clone(),
                        of,
                        known: known.to_vec(),
                        args: args.iter().map(|a| self.resolve(a)).collect(),
                    },
                    mismatch => mismatch,
                })?;
        }
        Ok(())
    }

    pub fn origin(&self, var: TyVar) -> Option<Span> {
        self.vars[var.0 as usize].origin
    }

    /// The variables that are still unbound and not from annotations.
    pub fn unbound(&self) -> Vec<TyVar> {
        self.unbound_since(0)
    }

    /// The variables made since there were `made` that are still unbound and
    /// not from annotations.
    pub fn unbound_since(&self, made: usize) -> Vec<TyVar> {
        (made..self.vars.len())
            .map(|i| TyVar(i as u32))
            .filter(|var| self.is_open(*var))
            .collect()
    }

    /// Whether the type of `var` is still to be found.
    pub fn is_open(&self, var: TyVar) -> bool {
        let info = &self.vars[var.0 as usize];
        info.binding.is_none() && info.rigid.is_none()
    }

    /// Makes `var`, which nothing decides, `ty`.
    pub fn settle(&mut self, var: TyVar, ty: Type) {
        if self.vars[var.0 as usize].binding.is_none() {
            self.var_mut(var.0 as usize).binding = Some(ty);
        }
    }

    /// Binds the open variables in `ty` to [`Type::Error`]: `ty` flows into
    /// code whose type is unknown, so nothing more can be learned about it.
    pub fn poison(&mut self, ty: &Type) {
        let ty = self.resolve(ty);
        let mut vars = Vec::new();
        collect_vars(&ty, &mut vars);
        for var in vars {
            if !self.is_rigid(var) {
                self.var_mut(var.0 as usize).binding = Some(Type::Error);
            }
        }
    }

    /// How many variables there are, for [`Subst::poison_since`].
    pub fn made(&self) -> usize {
        self.vars.len()
    }

    /// Binds the variables made since there were `made`, and still open, to
    /// [`Type::Error`]: what made them failed, and was reported.
    pub fn poison_since(&mut self, made: usize) {
        for index in made..self.vars.len() {
            if self.vars[index].binding.is_none() {
                self.var_mut(index).binding = Some(Type::Error);
            }
        }
    }

    /// Requires `ty` to implement every trait in `traits`. A variable
    /// remembers them, with `origin` as the code that asked; a compound type
    /// passes the structural ones to its parts.
    pub fn require(&mut self, ty: &Type, traits: Traits, origin: Span) -> Result<(), Mismatch> {
        self.satisfy(ty, traits, Some(origin))
    }

    fn satisfy(&mut self, ty: &Type, traits: Traits, origin: Option<Span>) -> Result<(), Mismatch> {
        if traits.is_empty() {
            return Ok(());
        }
        let ty = self.shallow(ty);
        let (has, parts): (Traits, Vec<Type>) = match &ty {
            Type::Var(var) => {
                let info = self.var_mut(var.0 as usize);
                if info.rigid.is_some() {
                    return match first_missing(traits, info.traits) {
                        Some(missing) => Err(Mismatch::Trait { ty, missing }),
                        None => Ok(()),
                    };
                }
                info.traits = info.traits.union(traits);
                if info.origin.is_none() {
                    info.origin = origin;
                }
                return Ok(());
            }
            Type::Error => return Ok(()),
            Type::Con(..) if self.stands_for(&ty).is_some() => {
                let body = self.stands_for(&ty).expect("checked");
                // An operator here is the representation's, and a function
                // elsewhere runs the `impl`: both have to do.
                let rest = self.through_impls(&ty, traits, origin)?;
                // `@noEq` stays on the named type even where an `opaque`
                // alias is transparent, so the representation's traits do
                // not leak back in (T102).
                let mut removed = Traits::default();
                (rest.iter())
                    .filter(|t| matches!(t, Trait::Eq | Trait::Ord | Trait::Hash))
                    .for_each(|t| removed.insert(t));
                if self.no_eq_type(&ty) {
                    self.structural(&ty, removed, origin)?;
                }
                return self.satisfy(&body, traits, origin);
            }
            Type::Con(TyCon::Named(_), _) if !self.builtin_impls.is_empty() => {
                let rest = self.through_impls(&ty, traits, origin)?;
                return self.structural(&ty, rest, origin);
            }
            Type::Con(con @ TyCon::Named(id), args) if self.lacks.contains_key(id) => {
                (con_traits(*con).without(self.lacks[id]), args.clone())
            }
            Type::Con(con, args) => (con_traits(*con), args.clone()),
            Type::Tuple(elements) => (
                Traits::of(&[Trait::Ord, Trait::Hash, Trait::Show]),
                elements.clone(),
            ),
            // Functions can be shown (as `<function>`), never compared.
            Type::Fun(..) => (Traits::of(&[Trait::Show]), Vec::new()),
        };
        self.satisfy_parts(&ty, traits, has, &parts, origin)
    }

    /// `traits` of `ty`, which has `has` itself when its `parts` have the
    /// structural ones.
    fn satisfy_parts(
        &mut self,
        ty: &Type,
        traits: Traits,
        has: Traits,
        parts: &[Type],
        origin: Option<Span>,
    ) -> Result<(), Mismatch> {
        if let Some(missing) = first_missing(traits, has) {
            return Err(Mismatch::Trait {
                ty: ty.clone(),
                missing,
            });
        }
        let mut structural = Traits::default();
        for t in traits.iter().filter(|t| t.structural()) {
            structural.insert(t);
        }
        for part in parts {
            self.satisfy(part, structural, origin)?;
        }
        Ok(())
    }

    /// Satisfies through their `impl`s the traits of `traits` that the
    /// declared type `ty` has one for (T101), giving the others. Each
    /// `impl` is instantiated, so its bounds apply to the parts of `ty`.
    /// A type with its own `Eq` has no structural `Ord` or `Hash` (D78).
    /// One with only its own `Ord` keeps the structural `Eq`, on purpose:
    /// it sorts by name and still compares every field.
    fn through_impls(
        &mut self,
        ty: &Type,
        traits: Traits,
        origin: Option<Span>,
    ) -> Result<Traits, Mismatch> {
        let resolved = self.resolve(ty);
        let rest = self.instantiate_impls(ty, traits, origin)?;
        if self.builtin_impl(Trait::Eq, &resolved).is_some() {
            if let Some(missing) = [Trait::Ord, Trait::Hash]
                .into_iter()
                .find(|t| rest.contains(*t))
            {
                return Err(Mismatch::Trait {
                    ty: ty.clone(),
                    missing,
                });
            }
        }
        Ok(rest)
    }

    /// Requires what each `impl` for `ty` of a trait in `traits` needs of
    /// the parts of `ty`, giving the traits without one.
    fn instantiate_impls(
        &mut self,
        ty: &Type,
        traits: Traits,
        origin: Option<Span>,
    ) -> Result<Traits, Mismatch> {
        let resolved = self.resolve(ty);
        let mut rest = traits;
        // The traits without an `impl` are asked of the parts of `ty` anyway,
        // unless it stands for another type. Asked before the others, the
        // parts are known to have them.
        let mut others = Traits::default();
        if self.stands_for(ty).is_none() {
            (traits.iter())
                .filter(|t| t.structural() && self.builtin_impl(*t, &resolved).is_none())
                .for_each(|t| others.insert(t));
        }
        for t in traits.iter() {
            let Some(scheme) = self.builtin_impl(t, &resolved) else {
                continue;
            };
            // One for `box<int>` says nothing yet of `box<'a>`, with an `'a`
            // still to be found: what the structural trait asks for does for
            // it too, when the `impl` asks for no more than that.
            if self.for_some(t, &resolved) {
                if self.unlike_eq(t, &resolved) {
                    return Err(Mismatch::Trait {
                        ty: ty.clone(),
                        missing: t,
                    });
                }
                if self.holds(ty, t) || self.holds_when_asked(ty, others, t, origin) {
                    rest.remove(t);
                    continue;
                }
                if self.too_far() {
                    return Err(Mismatch::Infinite);
                }
                // The error for one without end names the type as it was.
                let saved = self.snapshot();
                self.narrowing += 1;
                let fresh = self.fresh_map(&scheme, origin);
                let narrowed = self.unify(&substitute(&scheme.ty, &fresh), ty);
                self.narrowing -= 1;
                match narrowed {
                    Err(Mismatch::Infinite) => self.rollback(saved),
                    _ => self.commit(saved),
                }
                narrowed?;
            } else {
                let fresh = self.fresh_map(&scheme, origin);
                self.unify(&substitute(&scheme.ty, &fresh), ty)?;
            }
            rest.remove(t);
        }
        Ok(rest)
    }

    /// Whether each type that `ty` can be has the built-in trait `t` once
    /// `t` and `others` are asked of its variables, which they then are.
    fn holds_when_asked(
        &mut self,
        ty: &Type,
        others: Traits,
        t: Trait,
        origin: Option<Span>,
    ) -> bool {
        let saved = self.snapshot();
        // An answer of its own, all of it now: what is left to look at may
        // have variables that are gone after the rollback.
        let guess = Look {
            looked: self.look.looked.clone(),
            guess: true,
            ..Look::default()
        };
        let before = std::mem::replace(&mut self.look, guess);
        let asked = others.union(Traits::of(&[t]));
        let holds = self.structural(ty, asked, origin).is_ok() && self.holds(ty, t);
        let guess = std::mem::replace(&mut self.look, before);
        if !holds {
            self.rollback(saved);
            return false;
        }
        // Not again for each type that holds one of them.
        if self.look.looking || self.look.guess {
            self.look.looked = guess.looked;
        }
        self.commit(saved);
        true
    }

    /// Whether types are narrowed to those that an `impl` is for without
    /// end: one for `box<(w<'a>, 'b)>` makes a larger type of `'a`, for which
    /// the same is asked again.
    fn too_far(&mut self) -> bool {
        const DEEPEST: usize = 32;
        const MOST: usize = 200;
        if self.narrowing == 0 && !self.look.looking && !self.look.guess {
            self.steps = 0;
        }
        self.steps += 1;
        self.narrowing >= DEEPEST || self.steps >= MOST
    }

    /// Whether the `impl`s of the built-in trait `t` that could be for `ty`
    /// are each only for some of what `ty` can still be.
    fn for_some(&self, t: Trait, ty: &Type) -> bool {
        !(self.builtin_impls.iter()).any(|(of, scheme)| {
            *of == t && overlap([(&scheme.ty, ty)]) && covers(&scheme.ty, ty, &mut HashMap::new())
        })
    }

    /// Whether `ty` can become a type with an `Eq` of its own and no `t`,
    /// `Ord` or `Hash`, of its own: the structural one is not for it (§8).
    pub(crate) fn unlike_eq(&self, t: Trait, ty: &Type) -> bool {
        let of = |t: Trait| (self.builtin_impls.iter()).filter(move |(of, _)| *of == t);
        matches!(t, Trait::Ord | Trait::Hash)
            && (of(Trait::Eq))
                .filter(|(_, eq)| overlap([(&eq.ty, ty)]))
                .any(|(_, eq)| !of(t).any(|(_, own)| covers(&own.ty, &eq.ty, &mut HashMap::new())))
    }

    /// The `impl` of the built-in trait `t` that covers `ty`, if any.
    pub fn builtin_impl(&self, t: Trait, ty: &Type) -> Option<Scheme> {
        self.builtin_impls
            .iter()
            .find(|(of, scheme)| *of == t && overlap([(&scheme.ty, ty)]))
            .map(|(_, scheme)| scheme.clone())
    }

    /// The structural `traits` of the declared type `ty`, as for a type
    /// without `impl`s.
    fn structural(
        &mut self,
        ty: &Type,
        traits: Traits,
        origin: Option<Span>,
    ) -> Result<(), Mismatch> {
        if traits.is_empty() {
            return Ok(());
        }
        let Type::Con(con @ TyCon::Named(id), args) = ty else {
            unreachable!("a declared type");
        };
        let has = con_traits(*con).without(self.lacks.get(id).copied().unwrap_or_default());
        self.satisfy_parts(ty, traits, has, args, origin)?;
        self.through_body(*id, args, traits, origin)
    }

    /// Requires `traits` of what the declared type `id` holds at `args`,
    /// where an `impl` in it is not for every type ([`Subst::conditional`]).
    /// Elsewhere its arguments and [`Subst::lacks`] say it all.
    fn through_body(
        &mut self,
        id: DefId,
        args: &[Type],
        mut traits: Traits,
        origin: Option<Span>,
    ) -> Result<(), Mismatch> {
        // More types than any program has, in one: refused, as a trait that
        // was not looked for to the end may be missing.
        const MOST: usize = 10_000;
        let Some(held) = self.conditional.get(&id) else {
            return Ok(());
        };
        if held.no_show {
            traits.remove(Trait::Show);
        }
        if traits.is_empty() {
            return Ok(());
        }
        let map = (held.params.iter().copied())
            .zip(args.iter().cloned())
            .collect();
        let types: Vec<Type> = held.types.iter().map(|t| substitute(t, &map)).collect();
        let args: Vec<Type> = args.iter().map(|arg| self.resolve(arg)).collect();
        // A type that holds itself at ever larger types has no end. No code
        // is made for one this large, which is an error of its own.
        if !code_fits(&args) {
            return Ok(());
        }
        if self.look.looked.len() >= MOST {
            let ty = Type::Con(TyCon::Named(id), args);
            let missing = traits.iter().next().expect("asked for one");
            return Err(Mismatch::Trait { ty, missing });
        }
        if !self.look.looked.insert((id, args, traits.0)) {
            return Ok(());
        }
        // One after the other and not inside each other: a type can hold
        // thousands, one in the next.
        self.look
            .to_look
            .extend(types.into_iter().rev().map(|ty| (ty, traits)));
        if self.look.looking {
            return Ok(());
        }
        self.look.looking = true;
        let saved = self.snapshot();
        let mut result = Ok(());
        while let Some((ty, traits)) = self.look.to_look.pop() {
            result = self.satisfy(&ty, traits, origin);
            if result.is_err() {
                break;
            }
        }
        self.look.looking = false;
        self.look.to_look.clear();
        if !self.look.guess {
            self.look.looked.clear();
        }
        // The error for a type without end names it as it was.
        match result {
            Err(Mismatch::Infinite) => self.rollback(saved),
            _ => self.commit(saved),
        }
        result
    }

    /// `ty` with its outermost variables followed, compressing paths.
    pub fn shallow(&mut self, ty: &Type) -> Type {
        match ty {
            Type::Var(var) => match self.vars[var.0 as usize].binding.clone() {
                Some(bound) => {
                    let root = self.shallow(&bound);
                    self.var_mut(var.0 as usize).binding = Some(root.clone());
                    root
                }
                None => ty.clone(),
            },
            _ => ty.clone(),
        }
    }

    /// `ty` with every bound variable replaced, all the way down.
    pub fn resolve(&mut self, ty: &Type) -> Type {
        match self.shallow(ty) {
            Type::Con(con, args) => Type::Con(con, args.iter().map(|t| self.resolve(t)).collect()),
            Type::Tuple(elements) => {
                Type::Tuple(elements.iter().map(|t| self.resolve(t)).collect())
            }
            Type::Fun(params, ret) => Type::Fun(
                params.iter().map(|p| p.map(|t| self.resolve(t))).collect(),
                Box::new(self.resolve(&ret)),
            ),
            other => other,
        }
    }

    pub fn unify(&mut self, a: &Type, b: &Type) -> Result<(), Mismatch> {
        let a = self.shallow(a);
        let b = self.shallow(b);
        match (&a, &b) {
            (Type::Error, _) | (_, Type::Error) => Ok(()),
            (Type::Var(x), Type::Var(y)) if x == y => Ok(()),
            (Type::Var(var), other) | (other, Type::Var(var)) if !self.is_rigid(*var) => {
                // As a `box<'a>` is an `'a` in the file of `opaque type box<'a>
                // = 'a`.
                let mut same = other.clone();
                while let Some(body) = self.unfold_here(&same) {
                    same = self.shallow(&body);
                }
                if same == Type::Var(*var) {
                    return Ok(());
                }
                if self.represent(&same) == Type::Var(*var) {
                    return Err(Mismatch::Types);
                }
                let level = self.vars[var.0 as usize].level;
                if self.occurs(*var, level, other) {
                    return Err(Mismatch::Infinite);
                }
                let info = &self.vars[var.0 as usize];
                let (traits, declared) = (info.traits, info.declared.clone());
                let origin = info.origin;
                // The variable is `other` before `other` is asked for what
                // the variable must have. What is asked can come back to it:
                // `Into.into(x) == x` asks for `'a: Into<'a>`, and one `impl
                // Num` for `box<int>` makes the `'b` of `box<'b>` an `int`,
                // which is what an `impl` of `'b` waited for. Bound after
                // that, it could have become another type in the meantime.
                self.var_mut(var.0 as usize).binding = Some(other.clone());
                // What is asked of a key is not itself a key.
                let key = std::mem::take(&mut self.key);
                let mut result = self.satisfy(other, traits, origin);
                for (missing, args) in declared {
                    if result.is_ok() {
                        result = self.require_declared(other, missing, &args, origin);
                    }
                }
                self.key = key;
                // After an error the variable becomes `Error`, so the same
                // mistake is not reported again at each use.
                if result.is_err() {
                    self.var_mut(var.0 as usize).binding = Some(Type::Error);
                }
                result
            }
            (Type::Var(var), other) | (other, Type::Var(var)) => match self.unfold_here(other) {
                Some(body) => self.unify(&Type::Var(*var), &body),
                None => Err(Mismatch::Rigid {
                    var: *var,
                    other: other.clone(),
                }),
            },
            (Type::Con(c1, args1), Type::Con(c2, args2))
                if c1 == c2 && args1.len() == args2.len() =>
            {
                for (i, (x, y)) in args1.iter().zip(args2).enumerate() {
                    self.unify_at(self.key_in(self.key, c1, i), x, y)?;
                }
                Ok(())
            }
            (Type::Tuple(xs), Type::Tuple(ys)) if xs.len() == ys.len() => {
                for (x, y) in xs.iter().zip(ys) {
                    self.unify(x, y)?;
                }
                Ok(())
            }
            (Type::Fun(p1, r1), Type::Fun(p2, r2)) if pair_params(p1, p2).is_some() => {
                for (x, y) in pair_params(p1, p2).expect("checked") {
                    self.unify(x, y)?;
                }
                self.unify(r1, r2)
            }
            _ => match (self.unfold_here(&a), self.unfold_here(&b)) {
                (Some(a), _) => self.unify(&a, &b),
                (None, Some(b)) => self.unify(&a, &b),
                (None, None) => Err(Mismatch::Types),
            },
        }
    }

    /// What `ty` stands for in this file, unless it is in a key that would
    /// be hashed or compared otherwise as that.
    fn unfold_here(&self, ty: &Type) -> Option<Type> {
        let own = matches!(ty, Type::Con(TyCon::Named(id), _) if self.own_hash.contains(id));
        match self.key {
            Key::Seen => None,
            Key::Structural if own => None,
            _ => self.unfold(ty),
        }
    }

    /// [`Subst::unify`] of two arguments that are a `key` or not.
    fn unify_at(&mut self, key: Key, x: &Type, y: &Type) -> Result<(), Mismatch> {
        let before = std::mem::replace(&mut self.key, key);
        let fits = self.unify(x, y);
        self.key = before;
        fits
    }

    /// How the argument `i` of `con` is a key, where the type itself is
    /// `key`.
    fn key_in(&self, key: Key, con: &TyCon, i: usize) -> Key {
        let TyCon::Named(id) = con else {
            return key;
        };
        if key != Key::No && self.looks_inside.contains(id) {
            return Key::Seen;
        }
        let here = (self.hashed.get(id)).and_then(|keys| keys.get(i).copied());
        key.max(here.unwrap_or_default())
    }

    /// Finds which types of all files hash and compare in their own way, and
    /// which arguments of `types` and of the `traits` are a key: the first of
    /// each of `tables` (`Map.t` and `Set.t`), and what is one of those in
    /// what the type holds. Each of `traits` has its type, its parameters and
    /// its operations.
    pub fn mark_keys(
        &mut self,
        types: &FastMap<DefId, TypeDecl>,
        traits: &[(DefId, TyVar, &[TyVar], Vec<&Type>)],
        tables: &[DefId],
    ) {
        self.own_hash = (self.builtin_impls.iter())
            .filter(|(t, _)| matches!(t, Trait::Eq | Trait::Hash))
            .filter_map(|(_, scheme)| match &scheme.ty {
                Type::Con(TyCon::Named(id), _) => Some(*id),
                _ => None,
            })
            .collect();
        self.looks_inside = self.own_hash.clone();
        loop {
            let before = self.looks_inside.len();
            for (id, decl) in types {
                let mut named = HashSet::new();
                (decl.holds().iter()).for_each(|ty| named_in(ty, &mut named));
                if !self.looks_inside.is_disjoint(&named) {
                    self.looks_inside.insert(*id);
                }
            }
            if self.looks_inside.len() == before {
                break;
            }
        }
        self.mark_hashed(types, tables);
        self.mark_hashed_by(traits);
    }

    /// Finds [`Subst::hashed`].
    fn mark_hashed(&mut self, types: &FastMap<DefId, TypeDecl>, tables: &[DefId]) {
        self.hashed = (types.iter())
            .filter(|(_, decl)| !decl.params.is_empty())
            .map(|(id, decl)| (*id, vec![Key::No; decl.params.len()]))
            .collect();
        for table in tables {
            if let Some(key) = (self.hashed.get_mut(table)).and_then(|keys| keys.first_mut()) {
                *key = Key::Structural;
            }
        }
        let holds: Vec<_> = (self.hashed.keys())
            .map(|id| (*id, &types[id].params, types[id].holds()))
            .collect();
        loop {
            let mut changed = false;
            for (id, params, held) in &holds {
                let mut vars = Vec::new();
                (held.iter()).for_each(|ty| self.key_vars(ty, Key::No, &mut vars));
                let keys = self.hashed.get_mut(id).expect("in it from the start");
                changed |= raise(keys, params, &vars);
            }
            if !changed {
                return;
            }
        }
    }

    /// Collects the variables of `ty` that are in a key, and how, where `ty`
    /// itself is `key`.
    fn key_vars(&self, ty: &Type, key: Key, out: &mut Vec<(TyVar, Key)>) {
        match ty {
            Type::Var(var) if key != Key::No => out.push((*var, key)),
            Type::Con(con, args) => {
                for (i, arg) in args.iter().enumerate() {
                    self.key_vars(arg, self.key_in(key, con, i), out);
                }
            }
            Type::Tuple(items) => items.iter().for_each(|ty| self.key_vars(ty, key, out)),
            Type::Fun(params, ret) => {
                (params.iter()).for_each(|param| self.key_vars(&param.ty, key, out));
                self.key_vars(ret, key, out);
            }
            Type::Var(_) | Type::Error => {}
        }
    }

    /// Finds [`Subst::hashed_by`].
    fn mark_hashed_by(&mut self, traits: &[(DefId, TyVar, &[TyVar], Vec<&Type>)]) {
        self.hashed_by = (traits.iter())
            .map(|(id, _, params, _)| (*id, (Key::No, vec![Key::No; params.len()])))
            .collect();
        loop {
            let mut changed = false;
            for (id, of, params, operations) in traits {
                let mut vars = Vec::new();
                (operations.iter()).for_each(|ty| self.key_vars(ty, Key::No, &mut vars));
                // A trait that an operation asks of a type of its own.
                for ty in operations {
                    let mut asked = Vec::new();
                    collect_vars(ty, &mut asked);
                    for var in asked {
                        for (t, args) in self.declared(var) {
                            let Some((own, keys)) = self.hashed_by.get(t) else {
                                continue;
                            };
                            vars.push((var, *own));
                            for (arg, key) in args.iter().zip(keys) {
                                self.key_vars(arg, *key, &mut vars);
                            }
                        }
                    }
                }
                let (own, keys) = self.hashed_by.get_mut(id).expect("in it from the start");
                changed |= raise(std::slice::from_mut(own), &[*of], &vars);
                changed |= raise(keys, params, &vars);
            }
            if !changed {
                return;
            }
        }
    }

    /// The `opaque` alias of this file that keeps `xs` and `ys` apart only
    /// because it is in a key of theirs ([`Subst::unfold_here`]).
    pub fn kept_apart(&mut self, xs: &[Type], ys: &[Type]) -> Option<DefId> {
        let mut named = HashSet::new();
        for ty in xs.iter().chain(ys) {
            named_in(&self.resolve(ty), &mut named);
        }
        named.retain(|id| self.transparent.contains_key(&TyCon::Named(*id)));
        // The one with an `impl` of its own, where there is one.
        let first = named
            .into_iter()
            .min_by_key(|id| (!self.own_hash.contains(id), *id))?;
        let hashed = std::mem::take(&mut self.hashed);
        let hashed_by = std::mem::take(&mut self.hashed_by);
        let saved = self.snapshot();
        let fit = xs.iter().zip(ys).all(|(x, y)| self.unify(x, y).is_ok());
        self.rollback(saved);
        (self.hashed, self.hashed_by) = (hashed, hashed_by);
        fit.then_some(first)
    }

    /// Whether `var` occurs in `ty`. Also lowers the level of every
    /// variable in `ty` to `level`, since `ty` is about to be reachable from
    /// a variable at that level.
    fn occurs(&mut self, var: TyVar, level: u32, ty: &Type) -> bool {
        match self.shallow(ty) {
            Type::Var(other) => {
                self.lower(&Type::Var(other), level);
                other == var
            }
            Type::Con(_, args) => args.iter().any(|t| self.occurs(var, level, t)),
            Type::Tuple(elements) => elements.iter().any(|t| self.occurs(var, level, t)),
            Type::Fun(params, ret) => {
                params.iter().any(|p| self.occurs(var, level, &p.ty))
                    || self.occurs(var, level, &ret)
            }
            Type::Error => false,
        }
    }

    /// Keeps `ty`, the type of a `let` that is not generalized, at the
    /// current level: its unbound variables are one type each, still to be
    /// found, so a later `let` that names the value, as in `let t = s`,
    /// must not take them for its own and generalize them.
    pub fn keep_mono(&mut self, ty: &Type) {
        self.lower(ty, self.level);
    }

    /// Lowers every unbound variable in `ty` to `level`, with the arguments
    /// of the declared traits it must implement: the type found for the
    /// variable decides those (T100), so they are generic only where it is.
    fn lower(&mut self, ty: &Type, level: u32) {
        let mut vars = Vec::new();
        collect_vars(&self.resolve(ty), &mut vars);
        while let Some(var) = vars.pop() {
            if self.level_of(var) <= level {
                continue;
            }
            self.var_mut(var.0 as usize).level = level;
            for (_, args) in self.declared(var).to_vec() {
                for arg in &args {
                    collect_vars(&self.resolve(arg), &mut vars);
                }
            }
        }
    }

    /// Adds to `vars` the parameters that only the declared traits of one of
    /// them mention, as the `'a` of `size: self => int` in `trait
    /// Sized<'a>`, where `new` says so: the `impl` found for each use
    /// decides them (B7).
    fn with_trait_params(&mut self, vars: &mut Vec<TyVar>, new: impl Fn(&VarInfo) -> bool) {
        let mut i = 0;
        while i < vars.len() {
            for (_, args) in self.declared(vars[i]).to_vec() {
                let mut more = Vec::new();
                for arg in &args {
                    collect_vars(&self.resolve(arg), &mut more);
                }
                for var in more {
                    if new(&self.vars[var.0 as usize]) && !vars.contains(&var) {
                        vars.push(var);
                    }
                }
            }
            i += 1;
        }
    }

    /// What an `impl` for `ty` with the trait arguments `args` is generic
    /// in, with the bounds of its `where`.
    pub fn impl_scheme(&mut self, ty: &Type, args: &[Type]) -> Scheme {
        let mut vars = Vec::new();
        collect_vars(ty, &mut vars);
        args.iter().for_each(|arg| collect_vars(arg, &mut vars));
        self.with_trait_params(&mut vars, |_| true);
        Scheme {
            bounds: (vars.iter())
                .map(|v| (*v, self.traits(*v)))
                .filter(|(_, traits)| !traits.is_empty())
                .collect(),
            declared: (vars.iter())
                .flat_map(|v| {
                    let declared = self.declared(*v).iter();
                    declared.map(move |(t, args)| (*v, *t, args.clone()))
                })
                .collect(),
            vars,
            ty: ty.clone(),
        }
    }

    /// The scheme of a `let` whose value had type `ty`: every unbound
    /// variable made inside the `let` becomes a parameter.
    pub fn generalize(&mut self, ty: &Type) -> Scheme {
        let ty = self.resolve(ty);
        let mut vars = Vec::new();
        collect_vars(&ty, &mut vars);
        vars.retain(|var| self.vars[var.0 as usize].level > self.level);
        let level = self.level;
        self.with_trait_params(&mut vars, |info| info.level > level);
        let bounds = vars
            .iter()
            .map(|var| (*var, self.traits(*var)))
            .filter(|(_, traits)| !traits.is_empty())
            .collect();
        let mut declared = Vec::new();
        for var in &vars {
            for (t, args) in self.declared(*var).to_vec() {
                let args = args.iter().map(|a| self.resolve(a)).collect();
                declared.push((*var, t, args));
            }
        }
        Scheme {
            vars,
            bounds,
            declared,
            ty,
        }
    }

    /// Puts what has been found of the variables that `scheme` is not
    /// generic in where it names them. The argument of a trait can be one:
    /// what a function keeps in a top-level `Shared` is of one type.
    pub fn resolve_scheme(&mut self, scheme: &mut Scheme) {
        scheme.ty = self.resolve(&scheme.ty);
        for (_, _, args) in &mut scheme.declared {
            args.iter_mut().for_each(|arg| *arg = self.resolve(arg));
        }
    }

    /// A copy of the scheme's type with fresh variables, used at `span`.
    pub fn instantiate(&mut self, scheme: &Scheme, span: Span) -> Type {
        self.instantiate_at(scheme, Some(span))
    }

    fn instantiate_at(&mut self, scheme: &Scheme, span: Option<Span>) -> Type {
        let fresh = self.fresh_map(scheme, span);
        substitute(&scheme.ty, &fresh)
    }

    /// A fresh variable for each of `scheme`'s, with its bounds.
    pub fn fresh_map(&mut self, scheme: &Scheme, span: Option<Span>) -> HashMap<TyVar, Type> {
        let fresh: HashMap<TyVar, Type> = scheme.vars.iter().map(|v| (*v, self.fresh())).collect();
        for (var, traits) in &scheme.bounds {
            if let Some(Type::Var(new)) = fresh.get(var) {
                let info = self.var_mut(new.0 as usize);
                info.traits = *traits;
                info.origin = span;
            }
        }
        for (var, t, args) in &scheme.declared {
            if let Some(Type::Var(new)) = fresh.get(var) {
                let args = args.iter().map(|a| substitute(a, &fresh)).collect();
                let info = self.var_mut(new.0 as usize);
                if !info.declared.iter().any(|(d, _)| d == t) {
                    info.declared.push((*t, args));
                }
                info.origin = info.origin.or(span);
            }
        }
        fresh
    }
}

/// `ty` with the variables in `map` replaced.
pub fn substitute(ty: &Type, map: &HashMap<TyVar, Type>) -> Type {
    match ty {
        Type::Var(var) => map.get(var).cloned().unwrap_or_else(|| ty.clone()),
        Type::Con(con, args) => Type::Con(*con, args.iter().map(|t| substitute(t, map)).collect()),
        Type::Tuple(elements) => Type::Tuple(elements.iter().map(|t| substitute(t, map)).collect()),
        Type::Fun(params, ret) => Type::Fun(
            params
                .iter()
                .map(|p| p.map(|t| substitute(t, map)))
                .collect(),
            Box::new(substitute(ret, map)),
        ),
        Type::Error => Type::Error,
    }
}

/// Writes types as in source: `int`, `array<'a>`, `(int, string) => bool`.
/// Variables from annotations keep their names (see [`Printer::with_names`]);
/// the others are named `'a`, `'b`, ... in the order they first appear,
/// skipping names already taken. One `Printer` keeps the names consistent
/// across several types.
pub struct Printer<'a> {
    names: HashMap<TyVar, String>,
    /// Source names for variables, used once a variable is printed.
    hints: HashMap<TyVar, String>,
    type_name: &'a dyn Fn(DefId) -> String,
}

impl<'a> Printer<'a> {
    pub fn new(type_name: &'a dyn Fn(DefId) -> String) -> Printer<'a> {
        Printer {
            names: HashMap::new(),
            hints: HashMap::new(),
            type_name,
        }
    }

    /// Gives these variables their names from the source.
    pub fn with_names(mut self, names: impl IntoIterator<Item = (TyVar, String)>) -> Self {
        self.hints.extend(names);
        self
    }

    /// Prints `ty`, which should already be resolved.
    pub fn print(&mut self, ty: &Type) -> String {
        self.print_all(std::slice::from_ref(ty)).remove(0)
    }

    /// Prints several types with one naming, so `'a` means the same variable
    /// in each.
    pub fn print_all(&mut self, types: &[Type]) -> Vec<String> {
        // Source names first, so no other variable takes them.
        let mut vars = Vec::new();
        for ty in types {
            collect_vars(ty, &mut vars);
        }
        for var in vars {
            if let Some(name) = self.hints.get(&var) {
                self.names.insert(var, name.clone());
            }
        }
        types.iter().map(|ty| self.write(ty)).collect()
    }

    /// Prints a scheme with its bounds: `('a, 'a) => 'a where 'a: Num`.
    pub fn print_scheme(&mut self, scheme: &Scheme) -> String {
        let ty = self.print(&scheme.ty);
        let bounds: Vec<String> = scheme
            .bounds
            .iter()
            .flat_map(|(var, traits)| {
                let var = self.write(&Type::Var(*var));
                traits
                    .minimal()
                    .map(move |t| format!("{var}: {}", t.name()))
            })
            .collect();
        let mut bounds = bounds;
        for (var, t, _) in &scheme.declared {
            let var = self.write(&Type::Var(*var));
            bounds.push(format!("{var}: {}", (self.type_name)(*t)));
        }
        if bounds.is_empty() {
            ty
        } else {
            format!("{ty} where {}", bounds.join(", "))
        }
    }

    fn write(&mut self, ty: &Type) -> String {
        match ty {
            Type::Var(var) => {
                if let Some(name) = self.names.get(var) {
                    return name.clone();
                }
                let name = (0..)
                    .map(var_name)
                    .find(|name| !self.names.values().any(|taken| taken == name))
                    .expect("names never run out");
                self.names.insert(*var, name.clone());
                name
            }
            Type::Con(con, args) => {
                let name = match con {
                    TyCon::Named(id) => (self.type_name)(*id),
                    other => other.name().to_string(),
                };
                if args.is_empty() {
                    name
                } else {
                    let args: Vec<String> = args.iter().map(|t| self.write(t)).collect();
                    format!("{name}<{}>", args.join(", "))
                }
            }
            Type::Tuple(elements) => {
                let elements: Vec<String> = elements.iter().map(|t| self.write(t)).collect();
                format!("({})", elements.join(", "))
            }
            Type::Fun(params, ret) => {
                let labeled = params.iter().any(|p| p.label.is_some());
                let params: Vec<String> = params
                    .iter()
                    .map(|p| {
                        let ty = self.write(&p.ty);
                        match &p.label {
                            // Like an optional record field: `~port?: int`.
                            Some(label) if p.optional => format!("~{label}?: {ty}"),
                            Some(label) => format!("~{label}: {ty}"),
                            None => ty,
                        }
                    })
                    .collect();
                let ret = self.write(ret);
                match params.as_slice() {
                    // `a => b`, unless `a` is itself a function or a tuple.
                    [single] if !labeled && !single.contains("=>") && !single.starts_with('(') => {
                        format!("{single} => {ret}")
                    }
                    _ => format!("({}) => {ret}", params.join(", ")),
                }
            }
            Type::Error => "_".to_string(),
        }
    }
}

/// Raises `keys`, those of `params`, to what `vars` say; whether one changed.
fn raise(keys: &mut [Key], params: &[TyVar], vars: &[(TyVar, Key)]) -> bool {
    let mut changed = false;
    for (key, param) in keys.iter_mut().zip(params) {
        let found = vars.iter().filter(|(var, _)| var == param).map(|(_, k)| *k);
        let most = found.fold(*key, Key::max);
        changed |= std::mem::replace(key, most) != most;
    }
    changed
}

/// Collects the declared types that `ty` names.
fn named_in(ty: &Type, out: &mut HashSet<DefId>) {
    match ty {
        Type::Con(con, args) => {
            if let TyCon::Named(id) = con {
                out.insert(*id);
            }
            args.iter().for_each(|ty| named_in(ty, out));
        }
        Type::Tuple(items) => items.iter().for_each(|ty| named_in(ty, out)),
        Type::Fun(params, ret) => {
            params.iter().for_each(|param| named_in(&param.ty, out));
            named_in(ret, out);
        }
        Type::Var(_) | Type::Error => {}
    }
}

/// The variables in `ty`, which is resolved, in order and once each.
pub fn collect_vars(ty: &Type, out: &mut Vec<TyVar>) {
    match ty {
        Type::Var(var) => {
            if !out.contains(var) {
                out.push(*var);
            }
        }
        Type::Con(_, args) => args.iter().for_each(|t| collect_vars(t, out)),
        Type::Tuple(elements) => elements.iter().for_each(|t| collect_vars(t, out)),
        Type::Fun(params, ret) => {
            params.iter().for_each(|p| collect_vars(&p.ty, out));
            collect_vars(ret, out);
        }
        Type::Error => {}
    }
}

/// `'a` ... `'z`, then `'a1`, `'b1`, ...
fn var_name(index: usize) -> String {
    let letter = (b'a' + (index % 26) as u8) as char;
    match index / 26 {
        0 => format!("'{letter}"),
        round => format!("'{letter}{round}"),
    }
}
