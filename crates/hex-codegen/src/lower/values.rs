//! Top-level values (T51, D15): `let limit = 10` outside a function.
//!
//! Each is computed once, before `main`, by the function `init`: module by
//! module in the order they depend on each other, which is the order the
//! resolver loaded them in, the main file last, and in the order written
//! in each. A panic there stops the program with status 101, as anywhere.
//! The value is kept in a global, which every function reads; the end of
//! the program releases it. A value with a generic type (D21.8), such as
//! `let empty = []`, has no effects and is lowered where it is used
//! instead, as a local one is.

use std::collections::HashMap;
use std::rc::Rc;

use hex_syntax::ast::{Let, Name, Pattern, PatternKind};

use super::closures::Lazy;
use super::{Builder, Lowerer};
use crate::ir::{Conv, FuncId, Function, GlobalId, Stmt, Ty, Value};

/// The names `pattern` binds, in order.
fn names(pattern: &Pattern) -> Vec<&Name> {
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

impl<'a> Lowerer<'a> {
    /// A global for each name the top-level values bind, or a lowering at
    /// each use for a generic one.
    pub(super) fn prepare_values(&mut self) {
        for (binding, module) in self.values.clone() {
            let generic_var = matches!(binding.pattern.kind, PatternKind::Var(_));
            for name in names(&binding.pattern) {
                let Some(&id) = self.res.bindings.get(&name.span) else {
                    continue;
                };
                let scheme = &self.checked.def_types[&id];
                if generic_var && !scheme.vars.is_empty() {
                    let lazy = Lazy {
                        value: Rc::new(binding.value.clone()),
                        itself: None,
                    };
                    self.top_lazy.insert(id, lazy);
                    continue;
                }
                let ty = scheme.ty.clone();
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
            borrowed: Vec::new(),
        });
        let values: Vec<(&'a Let, String)> = self.values.clone();
        let mut b = Builder::new(self, "init".to_string(), HashMap::new());
        for (binding, _) in values {
            if lazy(b.cx, binding) {
                continue;
            }
            let bound: Vec<_> = names(&binding.pattern)
                .into_iter()
                .filter_map(|name| b.cx.res.bindings.get(&name.span).copied())
                .collect();
            b.let_binding(binding);
            for id in bound {
                if let (Some(&global), Some(&var)) = (b.cx.globals.get(&id), b.locals.get(&id)) {
                    // Every task can read a top-level value, on any thread,
                    // so its counts change atomically (D41, T70).
                    if b.vars[var.0 as usize] == Ty::Obj {
                        b.let_(Ty::Unit, Value::Runtime("hex_share", vec![var]));
                    }
                    b.push(Stmt::SetGlobal(global, var));
                }
            }
        }
        let unit = b.unit();
        b.leave(Stmt::Return(unit));
        let (vars, body) = (b.vars, b.body);
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        Some(func)
    }
}

impl Lowerer<'_> {
    /// `hex_release_globals`, which releases every top-level object that
    /// is set: at the end of `hex_main`, and after a panic in `main` has
    /// unwound, when some may not be computed yet (D22).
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
            borrowed: Vec::new(),
        });
        let mut b = Builder::new(self, "hex_release_globals".to_string(), HashMap::new());
        b.release_values();
        let unit = b.unit();
        b.leave(Stmt::Return(unit));
        let (vars, body) = (b.vars, b.body);
        let target = &mut self.program.functions[func.0 as usize];
        target.vars = vars;
        target.body = body;
        func
    }
}

impl Builder<'_, '_> {
    /// Releases every top-level object, the last computed first.
    pub(super) fn release_values(&mut self) {
        let objects: Vec<GlobalId> = (0..self.cx.program.globals.len() as u32)
            .rev()
            .map(GlobalId)
            .filter(|g| self.cx.program.globals[g.0 as usize].1 == Ty::Obj)
            .collect();
        for global in objects {
            self.push(Stmt::DecGlobal(global));
        }
    }
}
