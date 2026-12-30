//! Room on the stack for tail calls in a `--release` program for Windows
//! (D418).
//!
//! There four parameters go in registers and the others on the stack, in a
//! place that the caller makes. A tail call puts those of its callee where
//! its own were, so they must fit: LLVM has no way to make the place larger
//! on Windows, and gives up. So a function that ends in a call to one with
//! more takes parameters that nothing sets or reads, as many as it needs,
//! and nothing is written for them but the size of the place.
//!
//! Who calls a function that is a value does not know it, so all of them,
//! and all calls of them, have room for the same number at least.

use crate::ir::{tail_return, Conv, Program, Stmt, Ty, Value};

/// How many parameters go in registers.
const REGISTERS: usize = 4;

/// The places that the parameters `params` take: a wide integer takes two,
/// and `unit` none.
pub fn places(params: impl Iterator<Item = Ty>) -> usize {
    params
        .map(|ty| match ty {
            Ty::Unit => 0,
            Ty::Int { bits: 128, .. } => 2,
            _ => 1,
        })
        .sum()
}

/// How many places each function takes, and each that is a value at least.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    functions: Vec<usize>,
    values: usize,
}

/// What a function ends in: a call of another one, or of a value with so
/// many places.
enum Tail {
    Function(usize),
    Value(usize),
}

impl Room {
    pub fn of(program: &Program) -> Room {
        let functions = &program.functions;
        let mut is_value = vec![false; functions.len()];
        let mut tails: Vec<Vec<Tail>> = Vec::with_capacity(functions.len());
        for function in functions {
            let mut ends = Vec::new();
            crate::rc::each_block(&function.body, &mut |block| {
                for (i, stmt) in block.iter().enumerate() {
                    let Stmt::Let(_, value) = stmt else { continue };
                    if let Value::FuncAddr(id) = value {
                        let id = id.0 as usize;
                        is_value[id] = functions[id].conv == Conv::Hex;
                    }
                    if function.conv != Conv::Hex || tail_return(block, i).is_none() {
                        continue;
                    }
                    match value {
                        Value::Call(id, _) | Value::Borrow(id, _) => {
                            ends.push(Tail::Function(id.0 as usize));
                        }
                        Value::CallClosure(_, args) => {
                            // It takes the closure first.
                            let args = args.iter().map(|a| function.vars[a.0 as usize]);
                            ends.push(Tail::Value(1 + places(args)));
                        }
                        _ => {}
                    }
                }
            });
            tails.push(ends);
        }
        let mut room = Room {
            functions: (functions.iter())
                .map(|f| places(f.params.iter().map(|p| f.vars[p.0 as usize])))
                .collect(),
            values: 0,
        };
        // Until nothing needs more: a function also needs what its callees
        // need for theirs. It ends, since no number is above the largest of
        // the program.
        loop {
            let mut is_done = true;
            for (i, ends) in tails.iter().enumerate() {
                let need = (ends.iter())
                    .map(|tail| match tail {
                        Tail::Function(id) => room.functions[*id],
                        Tail::Value(places) => room.for_value(*places),
                    })
                    .max()
                    .unwrap_or(0);
                if need <= REGISTERS || need <= room.functions[i] {
                    continue;
                }
                is_done = false;
                if is_value[i] {
                    room.values = room.values.max(need);
                }
                room.functions[i] = need;
            }
            for (places, _) in (room.functions.iter_mut().zip(&is_value)).filter(|(_, v)| **v) {
                if *places < room.values {
                    *places = room.values;
                    is_done = false;
                }
            }
            if is_done {
                return room;
            }
        }
    }

    /// How many places the function at `index` takes.
    pub fn for_function(&self, index: usize) -> usize {
        self.functions[index]
    }

    /// How many places a function that is a value takes, or a call of one,
    /// when its parameters take `places`.
    pub fn for_value(&self, places: usize) -> usize {
        places.max(self.values)
    }

    /// Whether a function that takes `places` has any on the stack.
    pub fn is_on_stack(places: usize) -> bool {
        places > REGISTERS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{FuncId, Function, VarId};

    const INT: Ty = Ty::Int {
        bits: 64,
        signed: true,
    };
    const WIDE: Ty = Ty::Int {
        bits: 128,
        signed: true,
    };

    /// A function of `params` that ends in `tail`, whose arguments are its
    /// first parameters.
    fn function(params: &[Ty], tail: Option<Value>) -> Function {
        let result = VarId(params.len() as u32);
        let mut body = Vec::new();
        body.extend(tail.map(|tail| Stmt::Let(result, tail)));
        body.push(Stmt::Return(result));
        Function {
            name: String::new(),
            export: None,
            conv: Conv::Hex,
            params: (0..params.len() as u32).map(VarId).collect(),
            ret: INT,
            vars: params.iter().copied().chain([INT]).collect(),
            body,
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
            parts: Vec::new(),
        }
    }

    fn call(id: u32) -> Option<Value> {
        Some(Value::Call(FuncId(id), Vec::new()))
    }

    fn room(functions: Vec<Function>) -> Vec<usize> {
        let program = Program {
            functions,
            ..Program::default()
        };
        Room::of(&program).functions
    }

    #[test]
    fn a_function_has_room_for_what_it_ends_in() {
        // The first ends in the second, and that in the third, which takes
        // seven places; the fourth is called by nobody.
        let functions = vec![
            function(&[INT], call(1)),
            function(&[INT; 5], call(2)),
            function(&[INT, WIDE, INT, WIDE, Ty::Unit, INT], None),
            function(&[INT; 2], None),
        ];
        assert_eq!(room(functions), [7, 7, 7, 2]);
        // Four are in registers, so nothing is needed for them.
        let functions = vec![function(&[INT], call(1)), function(&[INT; 4], None)];
        assert_eq!(room(functions), [1, 4]);
        // Each ends in the other.
        let functions = vec![
            function(&[INT; 2], call(1)),
            function(&[INT; 9], call(0)),
            function(&[INT; 12], call(0)),
        ];
        assert_eq!(room(functions), [9, 9, 12]);
    }

    #[test]
    fn all_functions_that_are_values_have_the_same_room() {
        let value = |id| Some(Value::FuncAddr(FuncId(id)));
        let mut makes = function(&[INT], None);
        for id in [1, 2] {
            makes
                .body
                .insert(0, Stmt::Let(VarId(1), value(id).unwrap()));
        }
        // The fourth ends in a call of a value with six arguments, before
        // which goes the closure itself.
        let args = (0..6).map(VarId).collect();
        let functions = vec![
            makes,
            function(&[Ty::Obj, INT], call(3)),
            function(&[Ty::Obj], None),
            function(&[INT; 6], Some(Value::CallClosure(VarId(0), args))),
        ];
        assert_eq!(room(functions), [1, 7, 7, 7]);
    }
}
