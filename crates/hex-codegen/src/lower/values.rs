//! Top-level values (T51, D15): `let limit = 10` outside a function.
//!
//! Each is computed once, before `main`, by the function `init`: module by
//! module in the order they depend on each other, which is the order the
//! resolver loaded them in, the main file last, and in the order written
//! in each. A panic there stops the program with status 101, as anywhere.
//! The value is kept in a global, which every function reads. It is made
//! immortal as it is set (T88): never counted again, nor freed, so reading
//! it, or what it holds, counts nothing, on any thread. A value with a generic type (D21.8), such as
//! `let empty = []`, has no effects and is lowered where it is used
//! instead, as a local one is.

use std::collections::HashMap;
use std::rc::Rc;

use hex_syntax::ast::{Expr, ExprKind, Let, Name, Pattern, PatternKind};
use hex_types::resolve::DefId;

use super::closures::{Lazy, PartOf};
use super::{Builder, Lowerer};
use crate::ir::{Conv, FuncId, Function, GlobalId, Stmt, Ty, Value};

/// The names `pattern` binds, in order.
pub(super) fn names(pattern: &Pattern) -> Vec<&Name> {
    match &pattern.kind {
        PatternKind::Var(name) => vec![name],
        PatternKind::As { pattern, name } => {
            let mut all = names(pattern);
            all.push(name);
            all
        }
        PatternKind::Tuple(parts) => parts.iter().flat_map(names).collect(),
        PatternKind::Constructor {
            args: Some(args), ..
        } => args.iter().flat_map(names).collect(),
        PatternKind::Record(fields) => fields
            .iter()
            .flat_map(|f| match &f.pattern {
                Some(p) => names(p),
                None => vec![&f.name],
            })
            .collect(),
        PatternKind::Array { elements, rest } => elements
            .iter()
            .chain(rest.as_deref())
            .flat_map(names)
            .collect(),
        // Every alternative binds the same names.
        PatternKind::Or(alternatives) => alternatives.first().map(names).unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// The parts of `value` that the parts of `pattern` take, where both are
/// written as tuples: `(a, b)` and `(x => x, 1)`.
pub(super) fn pairs<'e>(pattern: &'e Pattern, value: &'e Expr) -> Vec<(&'e Pattern, &'e Expr)> {
    match (&pattern.kind, &value.kind) {
        (PatternKind::Tuple(parts), ExprKind::Tuple(values)) if parts.len() == values.len() => {
            (parts.iter().zip(values))
                .flat_map(|(part, value)| pairs(part, value))
                .collect()
        }
        _ => vec![(pattern, value)],
    }
}

impl Lowerer<'_> {
    /// The names of `binding` with a generic type, which are lowered at
    /// each use.
    pub(super) fn generic_names(&self, binding: &Let) -> Vec<(DefId, Lazy)> {
        let mut found = Vec::new();
        let others = self.checked.taken_apart.get(&binding.value.span);
        for (pattern, value) in pairs(&binding.pattern, &binding.value) {
            let ids: Vec<DefId> = names(pattern)
                .into_iter()
                .filter_map(|name| self.res.bindings.get(&name.span).copied())
                .filter(|id| self.local_type(*id).is_some_and(|s| !s.vars.is_empty()))
                .collect();
            if ids.is_empty() {
                continue;
            }
            let part_of = match &pattern.kind {
                PatternKind::Var(_) => None,
                _ => Some(Rc::new(PartOf {
                    pattern: pattern.clone(),
                    others: others.cloned().unwrap_or_default(),
                })),
            };
            let value = Rc::new(value.clone());
            found.extend(
                ids.into_iter()
                    .map(|id| (id, Lazy::new(value.clone(), part_of.clone()))),
            );
        }
        found
    }
}

impl<'a> Lowerer<'a> {
    /// A global for each name the top-level values bind, or a lowering at
    /// each use for a generic one.
    pub(super) fn prepare_values(&mut self) {
        for (binding, module) in self.values.clone() {
            for (id, lazy) in self.generic_names(binding) {
                self.top_lazy.insert(id, lazy);
            }
            for name in names(&binding.pattern) {
                let Some(&id) = self.res.bindings.get(&name.span) else {
                    continue;
                };
                if self.top_lazy.contains_key(&id) {
                    continue;
                }
                let ty = self.checked.def_types[&id].ty.clone();
                let stored = self.ty(&ty, name.span);
                let qualified = if module.is_empty() {
                    name.text.clone()
                } else {
                    format!("{module}.{}", name.text)
                };
                let global = GlobalId(self.program.globals.len() as u32);
                self.program.globals.push((qualified, stored));
                self.globals.insert(id, global);
            }
        }
    }

    /// `init`, which computes every top-level value in order and keeps it
    /// in its global; `None` when there is nothing to compute.
    pub(super) fn init_function(&mut self) -> Option<FuncId> {
        let lazy = |l: &Self, binding: &Let| {
            let bound: Vec<_> = names(&binding.pattern)
                .into_iter()
                .filter_map(|name| l.res.bindings.get(&name.span).copied())
                .collect();
            !bound.is_empty() && bound.iter().all(|id| l.top_lazy.contains_key(id))
        };
        if self.values.iter().all(|(binding, _)| lazy(self, binding)) {
            return None;
        }
        let func = self.add(Function {
            name: "init".to_string(),
            export: None,
            conv: Conv::Hex,
            params: Vec::new(),
            ret: Ty::Unit,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        let values: Vec<(&'a Let, String)> = self.values.clone();
        self.init = Some(func);
        let mut kept = 0;
        let mut b = Builder::new(self, "init".to_string(), HashMap::new());
        for (binding, _) in values {
            if lazy(b.cx, binding) {
                continue;
            }
            let bound: Vec<_> = names(&binding.pattern)
                .into_iter()
                .filter_map(|name| b.cx.res.bindings.get(&name.span).copied())
                .collect();
            b.file = bound.first().map(|id| b.cx.res.def(*id).file);
            let entry = (kept, binding.pattern.span, b.file);
            b.cx.init_bindings.push(entry);
            b.let_binding(binding);
            for id in bound {
                if let (Some(&global), Some(&var)) = (b.cx.globals.get(&id), b.locals.get(&id)) {
                    // Every task can read a top-level value, on any thread:
                    // immortal, it is never counted (T88).
                    if b.vars[var.0 as usize] == Ty::Obj {
                        b.let_(Ty::Unit, Value::Runtime("hex_immortal", vec![var]));
                    }
                    b.push(Stmt::SetGlobal(global, var));
                    kept += 1;
                }
            }
        }
        let unit = b.unit();
        b.leave(Stmt::Return(unit));
        let (vars, body, boxes) = b.into_parts_and_boxes();
        let target = &mut self.program.functions[func.0 as usize];
        target.boxes = boxes;
        target.vars = vars;
        target.body = body;
        Some(func)
    }
}

impl Lowerer<'_> {
    /// `hex_release_globals`, which the runtime calls at the end of
    /// `hex_main` and after a panic in `main` has unwound (D22). Top-level
    /// objects are immortal (T88), so it has nothing left to release.
    pub(super) fn release_function(&mut self) -> FuncId {
        let func = self.add(Function {
            name: "hex_release_globals".to_string(),
            export: Some("hex_release_globals"),
            conv: Conv::C,
            params: Vec::new(),
            ret: Ty::Unit,
            vars: Vec::new(),
            body: Vec::new(),
            entry_cleanup: Vec::new(),
            parts: Vec::new(),
            borrowed: Vec::new(),
            boxes: Vec::new(),
        });
        let mut b = Builder::new(self, "hex_release_globals".to_string(), HashMap::new());
        let unit = b.unit();
        b.leave(Stmt::Return(unit));
        let (vars, body) = b.into_parts();
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }
}
