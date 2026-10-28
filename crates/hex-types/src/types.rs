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
    /// A type variable from an annotation (D5), such as `'a`, would have to
    /// be `other`: a concrete type, or another annotation variable.
    Rigid { var: TyVar, other: Type },
}

/// What [`Subst`] knows about one variable.
struct VarInfo {
    binding: Option<Type>,
    /// How many `let`s deep the variable was made. A `let` generalizes the
    /// unbound variables deeper than itself; binding a variable to a type
    /// lowers the levels inside that type to its own.
    level: u32,
    /// The name of a variable written in an annotation, such as `'a`. It
    /// stands for one type the caller chooses, so it never binds (D5).
    rigid: Option<String>,
}

/// The bindings of unification variables (a union-find with the
/// representative's type stored at each root), and the current `let` level.
#[derive(Default)]
pub struct Subst {
    vars: Vec<VarInfo>,
    level: u32,
}

impl Subst {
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
            (Type::Var(var), other) | (other, Type::Var(var)) if !self.is_rigid(*var) => {
                let level = self.vars[var.0 as usize].level;
                if self.occurs(*var, level, other) {
                    return Err(Mismatch::Infinite);
                }
                self.vars[var.0 as usize].binding = Some(other.clone());
                Ok(())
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
            (Type::Fun(p1, r1), Type::Fun(p2, r2)) if p1.len() == p2.len() => {
                for (x, y) in p1.iter().zip(p2) {
                    self.unify(x, y)?;
                }
                self.unify(r1, r2)
            }
            _ => Err(Mismatch::Types),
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
                params.iter().any(|t| self.occurs(var, level, t)) || self.occurs(var, level, &ret)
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
        Scheme { vars, ty }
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
                let params: Vec<String> = params.iter().map(|t| self.write(t)).collect();
                let ret = self.write(ret);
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
            params.iter().for_each(|t| collect_vars(t, out));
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
