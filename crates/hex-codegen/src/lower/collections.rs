//! `Map` and `Set` change the caller's place (D9, T58, D92).
//!
//! `set`, `add`, `delete` and `clear` are declared without a body. The
//! functions that do the work (`update`, `included`, `without`,
//! `excluded`, `cleared`) return the collection, and the call writes that
//! value back, so a shared one is copied first (D9). Show of `Map` and
//! `Set` is the `fromEntries` / `fromArray` text from D48, written by
//! `text` in each module; Show of
//! `Json.t` and `Json.decodeError` is `Json.text` and `Json.errorText`.

use hex_syntax::ast::Expr;
use hex_syntax::Span;
use hex_types::types::Param;
use hex_types::{DefId, TyCon, Type};

use super::{intrinsics, Builder, Lowerer};
use crate::ir::{Stmt, Ty, Value, VarId};

impl Lowerer<'_> {
    /// The instance of the stdlib's `module.name` at the concrete type
    /// `concrete`. A module of the program with that name is not it
    /// (D138).
    pub(super) fn stdlib_instance(
        &mut self,
        module: &str,
        name: &str,
        concrete: &Type,
        at: Span,
    ) -> Option<crate::ir::FuncId> {
        let id = self.stdlib_def(module, name)?;
        let scheme = self.checked.def_types.get(&id)?.clone();
        let mut subst = std::collections::HashMap::new();
        self.bind_at(&scheme.ty, concrete, &mut subst, at);
        Some(self.instance(id, subst, at))
    }

    /// The type of the stdlib's `module.name`, when the program has it.
    pub(super) fn stdlib_scheme(&self, module: &str, name: &str) -> Option<Type> {
        let id = self.stdlib_def(module, name)?;
        Some(self.checked.def_types.get(&id)?.ty.clone())
    }

    /// The function `name` of the stdlib's `module`: one of the module,
    /// not an operation or attribute of a derive in it, as the attribute
    /// `string` of `Json.Codec` beside `Json.string` (T413).
    fn stdlib_def(&self, module: &str, name: &str) -> Option<DefId> {
        let in_derive = |id: DefId| {
            (self.res.user_derives.values()).any(|d| {
                d.members.iter().any(|(_, m)| *m == id) || d.attributes.iter().any(|a| a.def == id)
            })
        };
        (self.bodies.keys())
            .copied()
            .filter(|id| self.res.def(*id).name == name && self.in_stdlib_module(*id, module))
            .filter(|id| !in_derive(*id))
            .min()
    }

    /// Whether `id` is defined in the stdlib's module `module`: in that
    /// file of the stdlib, not in a file of the program with its name.
    pub(super) fn in_stdlib_module(&self, id: DefId, module: &str) -> bool {
        let file = self.res.def(id).file;
        self.res.stdlib_files.contains(&file)
            && self
                .res
                .file_modules
                .get(file as usize)
                .is_some_and(|m| m == module)
    }

    /// The module and name of the stdlib type `id`, such as `("Channel",
    /// "receiver")`.
    pub(super) fn stdlib_name(&self, id: DefId) -> Option<(&str, &str)> {
        let def = self.res.def(id);
        if !self.res.stdlib_files.contains(&def.file) {
            return None;
        }
        let module = self.res.file_modules.get(def.file as usize)?;
        Some((module.as_str(), def.name.as_str()))
    }

    /// Whether `ty` is a `Map`, unfolding `Set` which is one.
    pub(super) fn is_hash_map(&self, ty: &Type) -> bool {
        let ty = self.unfold(ty);
        let Type::Con(TyCon::Named(id), _) = ty else {
            return false;
        };
        let Some(decl) = self.checked.types.get(&id) else {
            return false;
        };
        decl.name == "t" && self.in_stdlib_module(id, "Map")
    }

    /// The stdlib module and function that write Show of `ty`, for the
    /// types whose text is not the derived one (D48), and for an alias of
    /// one. An alias is expanded step by step, so Show can tell a set from
    /// the map it is stored as.
    pub(super) fn show_function(&self, ty: &Type) -> Option<(String, &'static str)> {
        let own = self.own_show_function(ty);
        own.or_else(|| self.show_function(&self.named_by(ty)?))
    }

    fn own_show_function(&self, ty: &Type) -> Option<(String, &'static str)> {
        let Type::Con(TyCon::Named(id), _) = ty else {
            return None;
        };
        let decl = self.checked.types.get(id)?;
        let (module, _) = self.stdlib_name(*id)?;
        let function = match (module, decl.name.as_str()) {
            ("Map" | "Set" | "Json" | "Shared" | "SharedMap" | "Time" | "Duration", "t") => "text",
            ("Json", "decodeError") => "errorText",
            ("Channel", "sender") => "senderText",
            ("Channel", "receiver") => "receiverText",
            ("Http", "request") => "requestText",
            ("Http", "router") => "routerText",
            _ => return None,
        };
        Some((module.to_string(), function))
    }
}

fn fun(params: Vec<Type>, ret: Type) -> Type {
    Type::Fun(
        params.into_iter().map(Param::positional).collect(),
        Box::new(ret),
    )
}

impl Builder<'_, '_> {
    /// `Map.set` / `delete` / `clear` and `Set.add` / `delete` / `clear`:
    /// `Some` when `(module, name)` is one of them.
    pub(super) fn collection_inout(
        &mut self,
        module: &str,
        name: &str,
        values: &[&Expr],
        span: Span,
    ) -> Option<VarId> {
        Some(match (module, name, values) {
            ("Map", "set", [place, key, value]) => {
                self.write_map("Map", "put", place, &[key, value], span)
            }
            // The new value comes back with the map (D319).
            ("Map", "update", [place, key, default, f]) => {
                let result = self.type_at(span);
                let stored = self.ty_at(span);
                let args = [*key, *default, *f];
                self.result_map("Map", "updated", place, &args, result, stored, span)
            }
            ("Map", "delete", [place, key]) => self.result_map(
                "Map",
                "without",
                place,
                &[key],
                Type::bool(),
                Ty::Bool,
                span,
            ),
            ("Map", "clear", [place]) => self.write_map("Map", "cleared", place, &[], span),
            ("Set", "add", [place, value]) => {
                self.write_map("Set", "included", place, &[value], span)
            }
            ("Set", "delete", [place, value]) => self.result_map(
                "Set",
                "excluded",
                place,
                &[value],
                Type::bool(),
                Ty::Bool,
                span,
            ),
            ("Set", "clear", [place]) => self.write_map("Set", "cleared", place, &[], span),
            ("Map", "set" | "update" | "delete" | "clear", _)
            | ("Set", "add" | "delete" | "clear", _) => {
                self.cx
                    .unsupported(&format!("`{module}.{name}`"), "T58", span);
                self.unit()
            }
            _ => return None,
        })
    }

    /// The text the stdlib's own Show function gives `value`, for the types
    /// of [`Lowerer::show_function`]. `borrow` means `value` is not an owned
    /// reference (a field of a derived Show).
    pub(super) fn collection_text(
        &mut self,
        value: VarId,
        ty: &Type,
        at: Span,
        borrow: bool,
    ) -> Option<VarId> {
        let (module, function) = self.cx.show_function(ty)?;
        let concrete = fun(vec![ty.clone()], Type::con(TyCon::String));
        let func = self.cx.stdlib_instance(&module, function, &concrete, at)?;
        // The call takes a reference of its own; a value stored as a number,
        // such as a `Duration.t`, has none to take (T72).
        if borrow && self.vars[value.0 as usize] == Ty::Obj {
            self.push(Stmt::Inc(value));
        }
        Some(self.let_(Ty::Obj, Value::Call(func, vec![value])))
    }

    /// Calls `helper`, which returns the collection, and stores it back.
    fn write_map(
        &mut self,
        module: &str,
        helper: &str,
        place: &Expr,
        args: &[&Expr],
        span: Span,
    ) -> VarId {
        let map_ty = self.helper_map(module, place);
        let site = self.place(place);
        let mut params = vec![map_ty.clone()];
        let mut computed = Vec::new();
        for arg in args {
            params.push(self.type_at(arg.span));
            computed.push(self.expr(arg));
        }
        let concrete = fun(params, map_ty);
        let Some(func) = self.cx.stdlib_instance(module, helper, &concrete, span) else {
            self.cx
                .unsupported(&format!("`{module}.{helper}`"), "T58", span);
            return self.unit();
        };
        self.modify(place, site, &mut |s, var, _| {
            let mut call = vec![var];
            call.extend(computed.iter().copied());
            let updated = s.let_(Ty::Obj, Value::Call(func, call));
            s.push(Stmt::Assign(var, updated));
        });
        self.unit()
    }

    /// Calls `helper`, which returns `(collection, result)`, stores the
    /// collection back and gives the result, of type `result` stored as
    /// `stored`: the bool of `delete`, the new value of `Map.update`.
    #[allow(clippy::too_many_arguments)]
    fn result_map(
        &mut self,
        module: &str,
        helper: &str,
        place: &Expr,
        args: &[&Expr],
        result: Type,
        stored: Ty,
        span: Span,
    ) -> VarId {
        let map_ty = self.helper_map(module, place);
        let site = self.place(place);
        let mut params = vec![map_ty.clone()];
        let mut computed = Vec::new();
        for arg in args {
            params.push(self.type_at(arg.span));
            computed.push(self.expr(arg));
        }
        let concrete = fun(params, Type::Tuple(vec![map_ty, result]));
        let out = self.var(stored);
        let empty = self.let_(stored, Value::Const(intrinsics::empty_of(stored)));
        self.push(Stmt::Assign(out, empty));
        let Some(func) = self.cx.stdlib_instance(module, helper, &concrete, span) else {
            self.cx
                .unsupported(&format!("`{module}.{helper}`"), "T58", span);
            return out;
        };
        self.modify(place, site, &mut |s, var, _| {
            let mut call = vec![var];
            call.extend(computed.iter().copied());
            let pair = s.let_(Ty::Obj, Value::Call(func, call));
            // `Field` keeps its own reference, so dropping the pair leaves
            // the collection and the result alive for the caller.
            let map = s.field(pair, Some(0), Ty::Obj);
            let value = s.field(pair, Some(1), stored);
            s.push(Stmt::Assign(var, map));
            s.push(Stmt::Assign(out, value));
        });
        out
    }

    /// The type `helper` is checked against. `Map` helpers see through
    /// `Set`, which is a `Map` of `()`.
    fn helper_map(&mut self, module: &str, place: &Expr) -> Type {
        let ty = self.type_at(place.span);
        if module == "Map" {
            self.cx.unfold(&ty)
        } else {
            ty
        }
    }
}
