//! Types, unification variables and their substitution.

use std::collections::HashMap;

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
    /// `(a, b) => c`
    Fun(Vec<Type>, Box<Type>),
    /// The type of an expression that already has an error. It unifies
    /// with everything, so one mistake gives one message.
    Error,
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

    fn name(self) -> &'static str {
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

/// A type with variables to replace by fresh ones at each use, such as
/// `'a => option<'a>` for `Some`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scheme {
    pub vars: Vec<TyVar>,
    pub ty: Type,
}

impl Scheme {
    pub fn mono(ty: Type) -> Scheme {
        Scheme {
            vars: Vec::new(),
            ty,
        }
    }
}

/// Why two types do not unify.
pub enum Mismatch {
    /// Different types.
    Types,
    /// A variable would contain itself, as in `x => x(x)`.
    Infinite,
}

/// The bindings of unification variables (a union-find with the
/// representative's type stored at each root).
#[derive(Default)]
pub struct Subst {
    bindings: Vec<Option<Type>>,
}

impl Subst {
    pub fn fresh(&mut self) -> Type {
        let var = TyVar(self.bindings.len() as u32);
        self.bindings.push(None);
        Type::Var(var)
    }

    /// `ty` with its outermost variables followed, compressing paths.
    pub fn shallow(&mut self, ty: &Type) -> Type {
        match ty {
            Type::Var(var) => match self.bindings[var.0 as usize].clone() {
                Some(bound) => {
                    let root = self.shallow(&bound);
                    self.bindings[var.0 as usize] = Some(root.clone());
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
                params.iter().map(|t| self.resolve(t)).collect(),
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
            (Type::Var(var), other) | (other, Type::Var(var)) => {
                if self.occurs(*var, other) {
                    return Err(Mismatch::Infinite);
                }
                self.bindings[var.0 as usize] = Some(other.clone());
                Ok(())
            }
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
            (Type::Fun(p1, r1), Type::Fun(p2, r2)) if p1.len() == p2.len() => {
                for (x, y) in p1.iter().zip(p2) {
                    self.unify(x, y)?;
                }
                self.unify(r1, r2)
            }
            _ => Err(Mismatch::Types),
        }
    }

    fn occurs(&mut self, var: TyVar, ty: &Type) -> bool {
        match self.shallow(ty) {
            Type::Var(other) => other == var,
            Type::Con(_, args) => args.iter().any(|t| self.occurs(var, t)),
            Type::Tuple(elements) => elements.iter().any(|t| self.occurs(var, t)),
            Type::Fun(params, ret) => {
                params.iter().any(|t| self.occurs(var, t)) || self.occurs(var, &ret)
            }
            Type::Error => false,
        }
    }

    pub fn instantiate(&mut self, scheme: &Scheme) -> Type {
        let fresh: HashMap<TyVar, Type> = scheme.vars.iter().map(|v| (*v, self.fresh())).collect();
        replace(&scheme.ty, &fresh)
    }
}

fn replace(ty: &Type, map: &HashMap<TyVar, Type>) -> Type {
    match ty {
        Type::Var(var) => map.get(var).cloned().unwrap_or_else(|| ty.clone()),
        Type::Con(con, args) => Type::Con(*con, args.iter().map(|t| replace(t, map)).collect()),
        Type::Tuple(elements) => Type::Tuple(elements.iter().map(|t| replace(t, map)).collect()),
        Type::Fun(params, ret) => Type::Fun(
            params.iter().map(|t| replace(t, map)).collect(),
            Box::new(replace(ret, map)),
        ),
        Type::Error => Type::Error,
    }
}

/// Writes types as in source: `int`, `array<'a>`, `(int, string) => bool`.
/// Variables are named `'a`, `'b`, ... in the order they first appear, and
/// one `Printer` keeps the names consistent across several types.
pub struct Printer<'a> {
    names: HashMap<TyVar, String>,
    type_name: &'a dyn Fn(DefId) -> String,
}

impl<'a> Printer<'a> {
    pub fn new(type_name: &'a dyn Fn(DefId) -> String) -> Printer<'a> {
        Printer {
            names: HashMap::new(),
            type_name,
        }
    }

    /// Prints `ty`, which should already be resolved.
    pub fn print(&mut self, ty: &Type) -> String {
        match ty {
            Type::Var(var) => {
                let next = self.names.len();
                self.names
                    .entry(*var)
                    .or_insert_with(|| var_name(next))
                    .clone()
            }
            Type::Con(con, args) => {
                let name = match con {
                    TyCon::Named(id) => (self.type_name)(*id),
                    other => other.name().to_string(),
                };
                if args.is_empty() {
                    name
                } else {
                    let args: Vec<String> = args.iter().map(|t| self.print(t)).collect();
                    format!("{name}<{}>", args.join(", "))
                }
            }
            Type::Tuple(elements) => {
                let elements: Vec<String> = elements.iter().map(|t| self.print(t)).collect();
                format!("({})", elements.join(", "))
            }
            Type::Fun(params, ret) => {
                let params: Vec<String> = params.iter().map(|t| self.print(t)).collect();
                let ret = self.print(ret);
                match params.as_slice() {
                    // `a => b`, unless `a` is itself a function or a tuple.
                    [single] if !single.contains("=>") && !single.starts_with('(') => {
                        format!("{single} => {ret}")
                    }
                    _ => format!("({}) => {ret}", params.join(", ")),
                }
            }
            Type::Error => "_".to_string(),
        }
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
