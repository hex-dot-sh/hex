//! Whether each top-level value is computed before it is read (D15, D427).
//!
//! `init` computes the values in the order of the text, and those of a
//! module after those of the modules it names. A name is only known below
//! what declares it, so a value reads no later one by name. But an `impl`
//! or a derive runs where a trait is used, and that names no `impl`:
//!
//! ```text
//! let early = Go.go(3)
//! let later = `x${1 + 1}`
//! impl Go for int = { let go = _ => later }
//! ```
//!
//! `early` would read `later` as zero: a null reference, or a number that
//! is another one afterwards. So each value is followed here through the
//! functions it may run. A function whose address it takes counts too, as
//! nothing says when a closure is called; one that is only kept is then
//! refused as well, and the error tells how to write it.

use std::collections::HashSet;

use crate::ir::{FuncId, GlobalId, Program, Stmt, Value};
use crate::rc::each_block;

/// A top-level value that is read before it is computed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Early {
    pub global: GlobalId,
    /// The function that reads it.
    pub reader: FuncId,
    /// How many values were kept before the one that needs it.
    pub after: usize,
}

/// The values that `init` may read too early, each once.
pub fn check(program: &Program, init: FuncId) -> Vec<Early> {
    let mut look = Look {
        program,
        init,
        kept: 0,
        computed: HashSet::new(),
        // A function that reads only what is computed goes on doing so.
        seen: HashSet::from([init]),
        found: Vec::new(),
    };
    look.stmts(&program.functions[init.0 as usize].body);
    look.found
}

struct Look<'a> {
    program: &'a Program,
    init: FuncId,
    kept: usize,
    computed: HashSet<GlobalId>,
    seen: HashSet<FuncId>,
    found: Vec<Early>,
}

impl Look<'_> {
    /// The statements of `init`, in order.
    fn stmts(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            match stmt {
                Stmt::Let(_, value) => {
                    let mut next = Vec::new();
                    self.value(self.init, value, &mut next);
                    self.functions(next);
                }
                Stmt::SetGlobal(global, _) => {
                    self.computed.insert(*global);
                    self.kept += 1;
                }
                Stmt::If { then, else_, .. } => {
                    self.stmts(then);
                    self.stmts(else_);
                }
                Stmt::Loop { body, step, .. } => {
                    self.stmts(body);
                    self.stmts(step);
                }
                Stmt::Block { body, .. } => self.stmts(body),
                _ => {}
            }
        }
    }

    /// The functions `next`, and all that they may run.
    fn functions(&mut self, mut next: Vec<FuncId>) {
        let program = self.program;
        while let Some(id) = next.pop() {
            if !self.seen.insert(id) {
                continue;
            }
            each_block(&program.functions[id.0 as usize].body, &mut |stmts| {
                for stmt in stmts {
                    if let Stmt::Let(_, value) = stmt {
                        self.value(id, value, &mut next);
                    }
                }
            });
        }
    }

    /// What `value`, in the function `reader`, reads, and the functions it
    /// may run.
    fn value(&mut self, reader: FuncId, value: &Value, next: &mut Vec<FuncId>) {
        match value {
            Value::Call(callee, _) | Value::Borrow(callee, _) | Value::FuncAddr(callee) => {
                next.push(*callee);
            }
            Value::Global(global)
                if !self.computed.contains(global)
                    && self.found.iter().all(|early| early.global != *global) =>
            {
                self.found.push(Early {
                    global: *global,
                    reader,
                    after: self.kept,
                });
            }
            _ => {}
        }
    }
}
