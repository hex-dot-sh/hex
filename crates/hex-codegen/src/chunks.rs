//! `for` loops in chunks (T197, D30).
//!
//! A loop pays for each round from its task's budget, so that a task which
//! never calls anything still lets the others run. Paying each round means
//! a load, a store and a branch each round, and the store keeps LLVM from
//! making vector code of the loop. So a `for` loop, whose rounds are known
//! as it starts, becomes two loops: one over chunks of at most [`CHUNK`]
//! rounds, or [`CHUNK_OF_CALLS`], which pays for a whole chunk before it
//! runs it, and one over the rounds of a chunk, which pays nothing. When
//! its rounds call the runtime it only looks whether the budget is gone
//! ([`Charge::Look`]).
//!
//! Lowering writes the one loop ([`Charge::Chunks`]), and [`split`] makes
//! the two of it for the LLVM backend, so only in a `--release` build:
//!
//! - A debug build is for compiling fast. Two loops for every `for` took
//!   Cranelift a tenth longer on a large program, more than the code
//!   gains there; its loop keeps a budget point each round.
//! - The passes of [`crate::rc`] run before, on the one loop. They find
//!   what is live in a loop by going over it until nothing changes, again
//!   for each loop around it, so they take much longer with a second loop
//!   around every `for`.
//!
//! ```text
//! loop in chunks {                 stop, rounds = the first chunk
//!     body                         block b {
//! } step {                             loop counting rounds {
//!     last = counter == end                loop uncounted {
//!     if last { leave; break }                 body, `break` as `exit b`
//!     else { stay }                        } step {
//!     counter = counter + 1                    last = counter == stop
//! }                                            if last { break }
//!                                              else { stay }
//!                                              counter = counter + 1
//!                                          }
//!                                          done = counter == end
//!                                          if done { leave; break }
//!                                          else { stay }
//!                                      } step {
//!                                          counter = counter + 1
//!                                          stop, rounds = the next chunk
//!                                      }
//!                                  }
//! ```
//!
//! `leave` and `stay` are the releases [`crate::rc::insert`] put where the
//! loop ends and where it goes on.

use crate::ir::{ArithOp, Charge, Chunks, CmpOp, Const, Function, Stmt, Ty, Value, VarId};

/// The most rounds of a `for` loop between two budget points: a task's
/// budget is 20,000 rounds and function entries (D30), so a task lets
/// others run at most a twentieth of that later than it would.
pub(crate) const CHUNK: i128 = 1024;

/// The same for a loop whose rounds call the runtime. Such a call may go
/// over a long text, and nobody asks for the budget in it: with 1,024 of
/// them a task kept its worker for a tenth of a second (D479). Beside a
/// call, a budget point in 64 rounds costs next to nothing.
///
/// Each of the 64 may take long too, so each looks whether the monitor of
/// the scheduler took the budget (D480): a load and a branch.
const CHUNK_OF_CALLS: i128 = 64;

/// How many rounds the chunks of a loop with the body `body` have, and what
/// each of these does about the budget.
fn rounds_of(body: &[Stmt]) -> (i128, Charge) {
    fn calls(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|stmt| match stmt {
            // What makes the text of a panic runs once.
            Stmt::Let(_, Value::Runtime(name, _)) => !name.ends_with("_message"),
            Stmt::If { then, else_, .. } => calls(then) || calls(else_),
            Stmt::Block { body, .. } => calls(body),
            Stmt::Loop { body, step, .. } => calls(body) || calls(step),
            _ => false,
        })
    }
    if calls(body) {
        (CHUNK_OF_CALLS, Charge::Look)
    } else {
        (CHUNK, Charge::Free)
    }
}

const U64: Ty = Ty::Int {
    bits: 64,
    signed: false,
};

/// `function` with each of its loops marked [`Charge::Chunks`] as two
/// loops, or `None` when it has no such loop.
pub fn split(function: &Function) -> Option<Function> {
    fn marked(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|stmt| match stmt {
            Stmt::If { then, else_, .. } => marked(then) || marked(else_),
            Stmt::Block { body, .. } => marked(body),
            Stmt::Loop {
                body, step, charge, ..
            } => matches!(charge, Charge::Chunks(_)) || marked(body) || marked(step),
            _ => false,
        })
    }
    if !marked(&function.body) {
        return None;
    }
    let mut function = function.clone();
    let body = std::mem::take(&mut function.body);
    function.body = block(body, &mut function.vars);
    Some(function)
}

fn block(stmts: Vec<Stmt>, vars: &mut Vec<Ty>) -> Vec<Stmt> {
    let mut out = Vec::with_capacity(stmts.len());
    for stmt in stmts {
        match stmt {
            Stmt::If { cond, then, else_ } => out.push(Stmt::If {
                cond,
                then: block(then, vars),
                else_: block(else_, vars),
            }),
            Stmt::Block { label, body } => out.push(Stmt::Block {
                label,
                body: block(body, vars),
            }),
            Stmt::Loop {
                body,
                step,
                held,
                charge,
            } => {
                let body = block(body, vars);
                let step = block(step, vars);
                match charge {
                    Charge::Chunks(chunks) => match Step::read(step, &chunks) {
                        Ok(step) => chunked(&chunks, body, step, held, vars, &mut out),
                        // Not the step lowering writes: the loop stays
                        // one, with a budget point each round.
                        Err(step) => out.push(Stmt::Loop {
                            body,
                            step,
                            held,
                            charge: Charge::One,
                        }),
                    },
                    charge => out.push(Stmt::Loop {
                        body,
                        step,
                        held,
                        charge,
                    }),
                }
            }
            stmt => out.push(stmt),
        }
    }
    out
}

/// The step of a loop to split, as `Lowerer::rounds` writes it and
/// [`crate::rc::insert`] leaves it.
struct Step {
    /// Set to whether this round is the last.
    last: VarId,
    /// Runs when it is: releases, then the `break`.
    leave: Vec<Stmt>,
    /// What is released when it is not.
    stay: Vec<VarId>,
    /// Counts to the next round.
    advance: Vec<Stmt>,
}

impl Step {
    /// The parts of `step`, or `step` back when it is not of that shape.
    fn read(mut step: Vec<Stmt>, chunks: &Chunks) -> Result<Step, Vec<Stmt>> {
        let shape = match step.as_slice() {
            [Stmt::Let(last, Value::Compare(CmpOp::Eq, counter, end)), Stmt::If { cond, then, else_ }, ..] => {
                (*counter, *end, cond) == (chunks.counter, chunks.end, last)
                    && matches!(then.last(), Some(Stmt::Break))
                    && else_.iter().all(|stmt| matches!(stmt, Stmt::Dec(_)))
            }
            _ => false,
        };
        debug_assert!(shape, "the step of a `for` loop changed: {step:?}");
        if !shape {
            return Err(step);
        }
        let advance = step.split_off(2);
        let (Some(Stmt::If { then, else_, .. }), Some(Stmt::Let(last, _))) =
            (step.pop(), step.pop())
        else {
            unreachable!("checked above");
        };
        let stay = (else_.iter())
            .filter_map(|stmt| match stmt {
                Stmt::Dec(v) => Some(*v),
                _ => None,
            })
            .collect();
        Ok(Step {
            last,
            leave: then,
            stay,
            advance,
        })
    }
}

fn var(vars: &mut Vec<Ty>, ty: Ty) -> VarId {
    vars.push(ty);
    VarId(vars.len() as u32 - 1)
}

fn let_(out: &mut Vec<Stmt>, vars: &mut Vec<Ty>, ty: Ty, value: Value) -> VarId {
    let x = var(vars, ty);
    out.push(Stmt::Let(x, value));
    x
}

/// Writes the two loops of a `for` loop to `out`, as the module's picture
/// shows them.
fn chunked(
    chunks: &Chunks,
    mut body: Vec<Stmt>,
    step: Step,
    held: Vec<VarId>,
    vars: &mut Vec<Ty>,
    out: &mut Vec<Stmt>,
) {
    let Chunks {
        counter,
        end,
        down,
        label,
        at,
    } = *chunks;
    let ty = vars[counter.0 as usize];
    let op = if down {
        ArithOp::WrappingSub
    } else {
        ArithOp::WrappingAdd
    };
    // The counter's value in the last round of the chunk, and how many
    // rounds the chunk has.
    let stop = var(vars, ty);
    let rounds = var(vars, U64);
    let (most, look) = rounds_of(&body);
    chunk(chunks, most, stop, rounds, vars, out);

    // A `break` of the loop leaves both loops.
    leave_block(&mut body, label);
    let releases = |stay: &[VarId]| stay.iter().map(|v| Stmt::Dec(*v)).collect::<Vec<_>>();
    let mut inner_step = vec![
        Stmt::Let(step.last, Value::Compare(CmpOp::Eq, counter, stop)),
        Stmt::If {
            cond: step.last,
            then: vec![Stmt::Break],
            else_: releases(&step.stay),
        },
    ];
    inner_step.extend(step.advance);
    let mut outer = vec![Stmt::Loop {
        body,
        step: inner_step,
        // As at the start of a round of the one loop.
        held: if look == Charge::Look {
            held.clone()
        } else {
            Vec::new()
        },
        charge: look,
    }];
    let done = let_(
        &mut outer,
        vars,
        Ty::Bool,
        Value::Compare(CmpOp::Eq, counter, end),
    );
    outer.push(Stmt::If {
        cond: done,
        then: step.leave,
        else_: releases(&step.stay),
    });

    let mut next_chunk = Vec::new();
    let one = let_(&mut next_chunk, vars, ty, Value::Const(Const::Int(1)));
    let next = let_(
        &mut next_chunk,
        vars,
        ty,
        Value::Arith(op, counter, one, at),
    );
    next_chunk.push(Stmt::Assign(counter, next));
    chunk(chunks, most, stop, rounds, vars, &mut next_chunk);

    out.push(Stmt::Block {
        label,
        body: vec![Stmt::Loop {
            body: outer,
            step: next_chunk,
            held,
            charge: Charge::Rounds(rounds),
        }],
    });
}

/// Sets `stop` to the last value of the chunk that starts at the counter,
/// and `rounds` to how many rounds the chunk has: `size` of them, or fewer
/// when `end` comes first.
fn chunk(
    chunks: &Chunks,
    size: i128,
    stop: VarId,
    rounds: VarId,
    vars: &mut Vec<Ty>,
    out: &mut Vec<Stmt>,
) {
    let Chunks {
        counter,
        end,
        down,
        at,
        ..
    } = *chunks;
    let ty = vars[counter.0 as usize];
    // How far `end` is. As an unsigned number it is right even when the
    // range holds more than half of all the integers.
    let from = let_(out, vars, U64, Value::IntToInt(counter));
    let to = let_(out, vars, U64, Value::IntToInt(end));
    let (far, near) = if down { (from, to) } else { (to, from) };
    let room = let_(
        out,
        vars,
        U64,
        Value::Arith(ArithOp::WrappingSub, far, near, at),
    );
    let most = let_(out, vars, U64, Value::Const(Const::Int(size - 1)));
    let whole = let_(out, vars, Ty::Bool, Value::Compare(CmpOp::Gt, room, most));

    let mut then = Vec::new();
    let ahead = let_(&mut then, vars, ty, Value::Const(Const::Int(size - 1)));
    let op = if down {
        ArithOp::WrappingSub
    } else {
        ArithOp::WrappingAdd
    };
    let last = let_(&mut then, vars, ty, Value::Arith(op, counter, ahead, at));
    then.push(Stmt::Assign(stop, last));
    let all = let_(&mut then, vars, U64, Value::Const(Const::Int(size)));
    then.push(Stmt::Assign(rounds, all));

    let mut else_ = Vec::new();
    let last = let_(&mut else_, vars, ty, Value::IntToInt(end));
    else_.push(Stmt::Assign(stop, last));
    let one = let_(&mut else_, vars, U64, Value::Const(Const::Int(1)));
    let left = let_(
        &mut else_,
        vars,
        U64,
        Value::Arith(ArithOp::WrappingAdd, room, one, at),
    );
    else_.push(Stmt::Assign(rounds, left));

    out.push(Stmt::If {
        cond: whole,
        then,
        else_,
    });
}

/// Turns each `break` of the loop whose body `stmts` is into a jump out
/// of the block `label`. A loop inside keeps its own.
fn leave_block(stmts: &mut [Stmt], label: u32) {
    for stmt in stmts {
        match stmt {
            Stmt::Break => *stmt = Stmt::Exit(label),
            Stmt::If { then, else_, .. } => {
                leave_block(then, label);
                leave_block(else_, label);
            }
            Stmt::Block { body, .. } => leave_block(body, label),
            _ => {}
        }
    }
}
