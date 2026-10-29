//! Explicit reference counting (D31): a reference is released right after
//! its last use, not at the end of its block.
//!
//! Every variable of type `obj` owns one reference. A statement either
//! consumes a variable, taking over its reference (calls to Hex functions,
//! constructors, `return`), or borrows it (runtime calls, `tag`). So:
//!
//! - a consuming use that is not the variable's last gets an `inc` before
//!   it, as the variable still needs its own reference;
//! - a last use that only borrows gets a `dec` right after it;
//! - a variable never used gets a `dec` right where it is defined, or at
//!   the start of the function for a parameter.
//!
//! M1 counts every reference; Perceus (M3) will remove pairs that cancel.

use std::collections::HashMap;

use crate::ir::{Function, Stmt, Ty, VarId};

/// Adds `inc` and `dec` to a function that has none.
pub fn insert(function: &mut Function) {
    let is_obj = |v: &VarId| function.vars[v.0 as usize] == Ty::Obj;
    let uses = |stmt: &Stmt| -> Vec<(VarId, bool)> {
        match stmt {
            Stmt::Let(_, value) => value.uses(),
            Stmt::Return(v) => vec![(*v, true)],
            Stmt::Inc(_) | Stmt::Dec(_) | Stmt::DecField(..) => Vec::new(),
        }
    };
    let mut last: HashMap<VarId, usize> = HashMap::new();
    for (i, stmt) in function.body.iter().enumerate() {
        for (v, _) in uses(stmt) {
            last.insert(v, i);
        }
    }

    let mut body = Vec::new();
    for p in function.params.iter().filter(|p| is_obj(p)) {
        if !last.contains_key(p) {
            body.push(Stmt::Dec(*p));
        }
    }
    for (i, stmt) in function.body.iter().enumerate() {
        let used: Vec<(VarId, bool)> = uses(stmt).into_iter().filter(|(v, _)| is_obj(v)).collect();
        let mut after = Vec::new();
        let mut seen: Vec<VarId> = Vec::new();
        for (v, _) in &used {
            if seen.contains(v) {
                continue;
            }
            seen.push(*v);
            let consumed = used.iter().filter(|(u, c)| u == v && *c).count();
            let is_last = last[v] == i;
            // The last use may take over the variable's own reference.
            let incs = if is_last {
                consumed.saturating_sub(1)
            } else {
                consumed
            };
            body.extend(std::iter::repeat_n(Stmt::Inc(*v), incs));
            if is_last && consumed == 0 {
                after.push(Stmt::Dec(*v));
            }
        }
        body.push(stmt.clone());
        if let Stmt::Let(v, _) = stmt {
            if is_obj(v) && !last.contains_key(v) {
                after.push(Stmt::Dec(*v));
            }
        }
        body.extend(after);
    }
    function.body = body;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Const, FuncId, Program, StrId, Value};

    fn function(params: Vec<VarId>, vars: Vec<Ty>, body: Vec<Stmt>) -> Function {
        Function {
            name: "f".to_string(),
            export: None,
            conv: crate::ir::Conv::Hex,
            params,
            ret: Ty::Unit,
            vars,
            body,
        }
    }

    fn show(f: Function) -> String {
        let mut f = f;
        insert(&mut f);
        Program {
            functions: vec![f],
            ..Program::default()
        }
        .to_string()
    }

    #[test]
    fn release_after_last_use() {
        let v = VarId;
        let body = vec![
            Stmt::Let(v(1), Value::Const(Const::Str(StrId(0)))),
            Stmt::Let(v(2), Value::Runtime("log", vec![v(1)])),
            Stmt::Let(v(3), Value::Call(FuncId(0), vec![v(0), v(0)])),
            Stmt::Let(v(4), Value::Const(Const::Str(StrId(0)))),
            Stmt::Return(v(2)),
        ];
        let vars = vec![Ty::Obj, Ty::Obj, Ty::Unit, Ty::Unit, Ty::Obj];
        insta::assert_snapshot!(show(function(vec![v(0)], vars, body)), @r"
        fn f(v0: obj) -> unit {
          v1: obj = str0
          v2: unit = runtime log(v1)
          dec v1
          inc v0
          v3: unit = call f(v0, v0)
          v4: obj = str0
          dec v4
          return v2
        }
        ");
    }

    #[test]
    fn unused_parameters_are_released_first() {
        let v = VarId;
        let body = vec![
            Stmt::Let(v(2), Value::Const(Const::Unit)),
            Stmt::Let(v(3), Value::Call(FuncId(0), vec![v(1)])),
            Stmt::Let(v(4), Value::Runtime("log", vec![v(1)])),
            Stmt::Return(v(2)),
        ];
        let vars = vec![Ty::Obj, Ty::Obj, Ty::Unit, Ty::Unit, Ty::Unit];
        insta::assert_snapshot!(show(function(vec![v(0), v(1)], vars, body)), @r"
        fn f(v0: obj, v1: obj) -> unit {
          dec v0
          v2: unit = ()
          inc v1
          v3: unit = call f(v1)
          v4: unit = runtime log(v1)
          dec v1
          return v2
        }
        ");
    }
}
