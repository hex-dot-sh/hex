//! Types, unification variables and their substitution.

use std::collections::{HashMap, HashSet};

use hex_syntax::ast::Decorator;
use hex_syntax::Span;

use crate::resolve::DefId;

/// A unification variable: an index into [`Subst`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TyVar(pub u32);

#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
fn pair_params<'p>(a: &'p [Param], b: &'p [Param]) -> Option<Vec<(&'p Type, &'p Type)>> {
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
    Unit,
    Array,
    Option,
    Result,
    /// A type declared in Hex: a user type, or a prelude type such as
    /// `fsError` (its name comes from the resolver).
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
    fn structural(self) -> bool {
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
fn con_traits(con: TyCon) -> Traits {
    use Trait::*;
    use TyCon::*;
    match con {
        Int | I8 | I16 | I32 | I64 | I128 | U8 | U16 | U32 | U64 | U128 => {
            Traits::of(&[Ord, Hash, Show, Integer])
        }
        Float | F32 => Traits::of(&[Ord, Hash, Show, Num]),
        // Declared types get the automatic traits structurally (§8); `@noEq`
        // and `@noShow` come with declarations in T24.
        Bool | Char | String | Unit | Array | Option | Result | Named(_) => {
            Traits::of(&[Ord, Hash, Show])
        }
    }
}

/// How `@deriving(json)` writes and reads one field of a record (T61).
#[derive(Clone, Debug, PartialEq)]
pub struct JsonField {
    /// The field's name in Hex.
    pub name: String,
    /// Its key in JSON, after `@json.case` and `@json.key`.
    pub key: String,
    /// `@json.skip`: never written, and read as `None`.
    pub skip: bool,
    /// `@json.default(value)`: the value when the key is missing.
    pub default: Option<JsonDefault>,
    /// `@json.string`: a number sent as a string.
    pub as_string: bool,
}

/// The literal of a `@json.default`.
#[derive(Clone, Debug, PartialEq)]
pub enum JsonDefault {
    Int(i128),
    Float(f64),
    Bool(bool),
    String(String),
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

/// A type with variables to replace by fresh ones at each use, such as
/// `'a => option<'a>` for `Some`, and the traits those variables need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scheme {
    pub vars: Vec<TyVar>,
    pub bounds: Vec<(TyVar, Traits)>,
    pub ty: Type,
}

impl Scheme {
    pub fn mono(ty: Type) -> Scheme {
        Scheme {
            vars: Vec::new(),
            bounds: Vec::new(),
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
    /// Field attributes such as `@json.key("id")`, which a type spread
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
}

/// The bindings of unification variables (a union-find with the
/// representative's type stored at each root), and the current `let` level.
#[derive(Clone, Default)]
pub struct Subst {
    vars: Vec<VarInfo>,
    level: u32,
    /// The `opaque` aliases of the file being checked, with their parameters
    /// and body: there, and only there, they match their representation
    /// (D29).
    pub transparent: HashMap<TyCon, (Vec<TyVar>, Type)>,
    /// Declared types that hold a function somewhere in their body. Like a
    /// function they can be shown, but never compared or hashed (§8).
    pub incomparable: HashSet<DefId>,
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

    /// The representation of `ty` if it is an `opaque` alias that is
    /// transparent here.
    fn unfold(&self, ty: &Type) -> Option<Type> {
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

    /// A variable for `'name` in an annotation, generalized by the `let` at
    /// `level`.
    pub fn fresh_rigid(&mut self, name: &str, level: u32) -> Type {
        self.new_var(level, Some(name.to_string()))
    }

    fn new_var(&mut self, level: u32, rigid: Option<String>) -> Type {
        let var = TyVar(self.vars.len() as u32);
        self.vars.push(VarInfo {
            binding: None,
            level,
            rigid,
            traits: Traits::default(),
            origin: None,
        });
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
        self.vars[var.0 as usize].traits = traits;
    }

    /// Records a `where` bound on an annotation variable.
    pub fn add_bound(&mut self, var: TyVar, t: Trait) {
        self.vars[var.0 as usize].traits.insert(t);
    }

    pub fn traits(&self, var: TyVar) -> Traits {
        self.vars[var.0 as usize].traits
    }

    pub fn origin(&self, var: TyVar) -> Option<Span> {
        self.vars[var.0 as usize].origin
    }

    /// The variables that are still unbound and not from annotations.
    pub fn unbound(&self) -> Vec<TyVar> {
        (0..self.vars.len())
            .map(|i| TyVar(i as u32))
            .filter(|var| {
                let info = &self.vars[var.0 as usize];
                info.binding.is_none() && info.rigid.is_none()
            })
            .collect()
    }

    /// Binds the open variables in `ty` to [`Type::Error`]: `ty` flows into
    /// code whose type is unknown, so nothing more can be learned about it.
    pub fn poison(&mut self, ty: &Type) {
        let ty = self.resolve(ty);
        let mut vars = Vec::new();
        collect_vars(&ty, &mut vars);
        for var in vars {
            if !self.is_rigid(var) {
                self.vars[var.0 as usize].binding = Some(Type::Error);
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
                let info = &mut self.vars[var.0 as usize];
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
            Type::Con(..) if self.unfold(&ty).is_some() => {
                let body = self.unfold(&ty).expect("checked");
                return self.satisfy(&body, traits, origin);
            }
            Type::Con(TyCon::Named(id), args) if self.incomparable.contains(id) => {
                (Traits::of(&[Trait::Show]), args.clone())
            }
            Type::Con(con, args) => (con_traits(*con), args.clone()),
            Type::Tuple(elements) => (
                Traits::of(&[Trait::Ord, Trait::Hash, Trait::Show]),
                elements.clone(),
            ),
            // Functions can be shown (as `<function>`), never compared.
            Type::Fun(..) => (Traits::of(&[Trait::Show]), Vec::new()),
        };
        if let Some(missing) = first_missing(traits, has) {
            return Err(Mismatch::Trait { ty, missing });
        }
        let mut structural = Traits::default();
        for t in traits.iter().filter(|t| t.structural()) {
            structural.insert(t);
        }
        for part in &parts {
            self.satisfy(part, structural, origin)?;
        }
        Ok(())
    }

    /// `ty` with its outermost variables followed, compressing paths.
    pub fn shallow(&mut self, ty: &Type) -> Type {
        match ty {
            Type::Var(var) => match self.vars[var.0 as usize].binding.clone() {
                Some(bound) => {
                    let root = self.shallow(&bound);
                    self.vars[var.0 as usize].binding = Some(root.clone());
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
                let VarInfo {
                    level,
                    traits,
                    origin,
                    ..
                } = self.vars[var.0 as usize];
                if self.occurs(*var, level, other) {
                    return Err(Mismatch::Infinite);
                }
                // After an error the variable becomes `Error`, so the same
                // mistake is not reported again at each use.
                let result = self.satisfy(other, traits, origin);
                let ty = if result.is_ok() {
                    other.clone()
                } else {
                    Type::Error
                };
                self.vars[var.0 as usize].binding = Some(ty);
                result
            }
            (Type::Var(var), other) | (other, Type::Var(var)) => Err(Mismatch::Rigid {
                var: *var,
                other: other.clone(),
            }),
            (Type::Con(c1, args1), Type::Con(c2, args2))
                if c1 == c2 && args1.len() == args2.len() =>
            {
                for (x, y) in args1.iter().zip(args2) {
                    self.unify(x, y)?;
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
            _ => match (self.unfold(&a), self.unfold(&b)) {
                (Some(a), _) => self.unify(&a, &b),
                (None, Some(b)) => self.unify(&a, &b),
                (None, None) => Err(Mismatch::Types),
            },
        }
    }

    /// Whether `var` occurs in `ty`. Also lowers the level of every
    /// variable in `ty` to `level`, since `ty` is about to be reachable from
    /// a variable at that level.
    fn occurs(&mut self, var: TyVar, level: u32, ty: &Type) -> bool {
        match self.shallow(ty) {
            Type::Var(other) => {
                let info = &mut self.vars[other.0 as usize];
                info.level = info.level.min(level);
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

    /// The scheme of a `let` whose value had type `ty`: every unbound
    /// variable made inside the `let` becomes a parameter.
    pub fn generalize(&mut self, ty: &Type) -> Scheme {
        let ty = self.resolve(ty);
        let mut vars = Vec::new();
        collect_vars(&ty, &mut vars);
        vars.retain(|var| self.vars[var.0 as usize].level > self.level);
        let bounds = vars
            .iter()
            .map(|var| (*var, self.traits(*var)))
            .filter(|(_, traits)| !traits.is_empty())
            .collect();
        Scheme { vars, bounds, ty }
    }

    /// A copy of the scheme's type with fresh variables, used at `span`.
    pub fn instantiate(&mut self, scheme: &Scheme, span: Span) -> Type {
        let fresh: HashMap<TyVar, Type> = scheme.vars.iter().map(|v| (*v, self.fresh())).collect();
        for (var, traits) in &scheme.bounds {
            if let Some(Type::Var(new)) = fresh.get(var) {
                let info = &mut self.vars[new.0 as usize];
                info.traits = *traits;
                info.origin = Some(span);
            }
        }
        substitute(&scheme.ty, &fresh)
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
