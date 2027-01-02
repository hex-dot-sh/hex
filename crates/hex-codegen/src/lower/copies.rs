//! The value of a `let mut` variable where it is read (B1–B3, D203,
//! D204).
//!
//! A read of a `let mut` variable `x` gives its value at that point, which
//! later writes do not change: `let y = { x }` keeps it, the bound of a
//! `for` is read once, and in `f(x, { x = 5; x })` the first argument is
//! the value before the block. Lowering hands out variables, not values, so
//! each read of `x` sets a copy, `t = x`, and the code that holds the read
//! holds `t`.
//!
//! Most copies are not needed: nothing writes `x` between the copy and the
//! last use of `t`, so `t` always holds what `x` does. [`settle`] finds
//! those, uses `x` in place of `t` and drops the copy, so that such a
//! function has the statements and the numbering it had before copies were
//! made. Only the copies that a write could change stay; an object one
//! holds then counts one more reference, which copy-on-write sees.
//!
//! A write of `x` is any statement that names `x` other than a copy from
//! it: lowering reads a `let mut` only through copies, and names the
//! variable itself where it assigns it or changes it in place (`=`, `Array.
//! push`, the uniqueness check before a change, a store into it).

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::inline::{each_stmt, reads, rename};
use crate::ir::{Charge, Stmt, Ty, VarId};

/// The copies whose variable may have been written since they were set.
type Dirty = BTreeSet<VarId>;

/// Drops the copies of `copies` (each `(copy, variable)`) that nothing
/// needs, from `body` and from `vars`. The variables made before the
/// first copy, the parameters among them, keep their numbers; those of
/// `boxes` ([`crate::ir::Function::boxes`]) get their new ones.
pub(super) fn settle(
    vars: &mut Vec<Ty>,
    body: &mut Vec<Stmt>,
    boxes: &mut [VarId],
    copies: &[(VarId, VarId)],
) {
    if copies.is_empty() {
        return;
    }
    let copied: HashMap<VarId, VarId> = copies.iter().copied().collect();
    let mut copies_of: HashMap<VarId, Vec<VarId>> = HashMap::new();
    for (copy, var) in copies {
        copies_of.entry(*var).or_default().push(*copy);
    }
    let mut flow = Flow {
        copied: &copied,
        copies_of: &copies_of,
        needed: HashSet::new(),
        loops: Vec::new(),
        blocks: Vec::new(),
        lost: false,
    };
    // A copy set anywhere else may hold something else: it stays.
    each_stmt(body, &mut |stmt| {
        if let Stmt::Let(v, _) | Stmt::Assign(v, _) = stmt {
            if copied.contains_key(v) && !is_copy(stmt, &copied) {
                flow.needed.insert(*v);
            }
        }
    });
    flow.stmts(body, Some(Dirty::new()));
    if flow.lost {
        return;
    }
    let gone: HashSet<VarId> = (copied.keys())
        .filter(|copy| !flow.needed.contains(copy))
        .copied()
        .collect();
    if gone.is_empty() {
        return;
    }
    drop_copies(body, &gone, &copied);
    let mut number = Vec::with_capacity(vars.len());
    let mut next = 0;
    for i in 0..vars.len() {
        number.push(VarId(next));
        if !gone.contains(&VarId(i as u32)) {
            next += 1;
        }
    }
    let renamed = |mut v: VarId| {
        while gone.contains(&v) {
            v = copied[&v];
        }
        number[v.0 as usize]
    };
    rename(body, &renamed, 0);
    for v in boxes {
        *v = renamed(*v);
    }
    let mut i = 0;
    vars.retain(|_| {
        i += 1;
        !gone.contains(&VarId(i - 1))
    });
}

/// Whether `stmt` is `copy = variable` for one of `copied`.
fn is_copy(stmt: &Stmt, copied: &HashMap<VarId, VarId>) -> bool {
    matches!(stmt, Stmt::Assign(copy, var) if copied.get(copy) == Some(var))
}

/// Removes the statements that set the copies in `gone`.
fn drop_copies(stmts: &mut Vec<Stmt>, gone: &HashSet<VarId>, copied: &HashMap<VarId, VarId>) {
    stmts.retain(|stmt| {
        !(is_copy(stmt, copied) && matches!(stmt, Stmt::Assign(copy, _) if gone.contains(copy)))
    });
    for stmt in stmts {
        match stmt {
            Stmt::If { then, else_, .. } => {
                drop_copies(then, gone, copied);
                drop_copies(else_, gone, copied);
            }
            Stmt::Loop { body, step, .. } => {
                drop_copies(body, gone, copied);
                drop_copies(step, gone, copied);
            }
            Stmt::Block { body, .. } => drop_copies(body, gone, copied),
            _ => {}
        }
    }
}

/// Goes through a function in the order it runs, with the copies that may
/// be out of date at each point, and finds those read there.
struct Flow<'a> {
    /// The variable each copy was set from.
    copied: &'a HashMap<VarId, VarId>,
    copies_of: &'a HashMap<VarId, Vec<VarId>>,
    /// The copies read where they may be out of date: they stay.
    needed: HashSet<VarId>,
    /// For each loop around, what is out of date where it is left with
    /// `break` and where `continue` goes; `None` where nothing goes.
    loops: Vec<(Option<Dirty>, Option<Dirty>)>,
    /// For each block around, its label and what is out of date where
    /// `exit` leaves it.
    blocks: Vec<(u32, Option<Dirty>)>,
    /// Set by a jump this does not follow: then every copy stays.
    lost: bool,
}

fn join(a: Option<Dirty>, b: Option<Dirty>) -> Option<Dirty> {
    match (a, b) {
        (None, x) | (x, None) => x,
        (Some(mut a), Some(b)) => {
            a.extend(b);
            Some(a)
        }
    }
}

impl Flow<'_> {
    /// What is out of date after `stmts`, run with `at` out of date before
    /// them; `None` when they never finish.
    fn stmts(&mut self, stmts: &[Stmt], mut at: Option<Dirty>) -> Option<Dirty> {
        for stmt in stmts {
            let mut dirty = at.take()?;
            at = match stmt {
                Stmt::If { cond, then, else_ } => {
                    self.read(*cond, &dirty);
                    let then = self.stmts(then, Some(dirty.clone()));
                    let else_ = self.stmts(else_, Some(dirty));
                    join(then, else_)
                }
                Stmt::Loop {
                    body, step, charge, ..
                } => {
                    // Every round starts with what is out of date before
                    // the loop, and the copies of what the loop writes.
                    let mut written = HashSet::new();
                    each_stmt(body, &mut |s| self.writes(s, &mut written));
                    each_stmt(step, &mut |s| self.writes(s, &mut written));
                    for var in written {
                        dirty.extend(self.copies_of.get(&var).into_iter().flatten());
                    }
                    match charge {
                        Charge::Rounds(v) => self.read(*v, &dirty),
                        Charge::Chunks(chunks) => {
                            self.read(chunks.counter, &dirty);
                            self.read(chunks.end, &dirty);
                        }
                        Charge::One | Charge::Free | Charge::Look => {}
                    }
                    self.loops.push((None, None));
                    let end = self.stmts(body, Some(dirty));
                    let next = join(end, self.loops.last_mut().and_then(|l| l.1.take()));
                    self.stmts(step, next);
                    self.loops.pop().and_then(|l| l.0)
                }
                Stmt::Block { label, body } => {
                    self.blocks.push((*label, None));
                    let end = self.stmts(body, Some(dirty));
                    let exit = self.blocks.pop().and_then(|b| b.1);
                    join(end, exit)
                }
                Stmt::Exit(label) => {
                    let found = self.blocks.iter_mut().rev().find(|b| b.0 == *label);
                    match found {
                        Some(block) => block.1 = join(block.1.take(), Some(dirty)),
                        None => self.lost = true,
                    }
                    None
                }
                Stmt::Break | Stmt::Continue => {
                    match self.loops.last_mut() {
                        Some((exit, next)) => {
                            let to = if matches!(stmt, Stmt::Break) {
                                exit
                            } else {
                                next
                            };
                            *to = join(to.take(), Some(dirty));
                        }
                        None => self.lost = true,
                    }
                    None
                }
                Stmt::Return(v) | Stmt::Panic(v, _) => {
                    self.read(*v, &dirty);
                    None
                }
                Stmt::Unreachable | Stmt::Unwind => None,
                _ => {
                    self.plain(stmt, &mut dirty);
                    Some(dirty)
                }
            };
        }
        at
    }

    /// A statement with no statements in it.
    fn plain(&mut self, stmt: &Stmt, dirty: &mut Dirty) {
        reads(stmt, &mut |v| self.read(v, dirty));
        if let Stmt::Shape(v, ..) = stmt {
            // What it tells of the object holds for the copy's object.
            self.read(*v, dirty);
        }
        if let Stmt::Assign(copy, _) = stmt {
            if is_copy(stmt, self.copied) {
                dirty.remove(copy);
                return;
            }
        }
        let mut written = HashSet::new();
        self.writes(stmt, &mut written);
        for var in written {
            dirty.extend(self.copies_of.get(&var).into_iter().flatten());
        }
    }

    fn read(&mut self, v: VarId, dirty: &Dirty) {
        if dirty.contains(&v) {
            self.needed.insert(v);
        }
    }

    /// Adds to `written` the copied variables `stmt` itself may write.
    fn writes(&self, stmt: &Stmt, written: &mut HashSet<VarId>) {
        let mut add = |v: VarId| {
            if self.copies_of.contains_key(&v) {
                written.insert(v);
            }
        };
        match stmt {
            Stmt::Assign(target, _) => add(*target),
            Stmt::If { .. }
            | Stmt::Loop { .. }
            | Stmt::Block { .. }
            | Stmt::Shape(..)
            | Stmt::Cover(_) => {}
            Stmt::Let(target, _) => {
                add(*target);
                reads(stmt, &mut add);
            }
            _ => reads(stmt, &mut add),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{ArithOp, CmpOp, Const, LocId, Value};

    const INT: Ty = Ty::Int {
        bits: 64,
        signed: true,
    };

    fn v(i: u32) -> VarId {
        VarId(i)
    }

    #[test]
    fn a_copy_nothing_changes_is_dropped() {
        // x = 1; t = x; y = t + t; x = y: as if read where it is.
        let mut vars = vec![INT, INT, INT];
        let mut body = vec![
            Stmt::Let(v(0), Value::Const(Const::Int(1))),
            Stmt::Assign(v(1), v(0)),
            Stmt::Let(v(2), Value::Arith(ArithOp::Add, v(1), v(1), LocId(0))),
            Stmt::Assign(v(0), v(2)),
        ];
        settle(&mut vars, &mut body, &mut [], &[(v(1), v(0))]);
        assert_eq!(vars, vec![INT, INT]);
        assert_eq!(
            body,
            vec![
                Stmt::Let(v(0), Value::Const(Const::Int(1))),
                Stmt::Let(v(1), Value::Arith(ArithOp::Add, v(0), v(0), LocId(0))),
                Stmt::Assign(v(0), v(1)),
            ]
        );
    }

    #[test]
    fn a_copy_read_after_a_write_stays() {
        // t = x; x = 5; return t
        let mut vars = vec![INT, INT, INT];
        let body = vec![
            Stmt::Let(v(0), Value::Const(Const::Int(1))),
            Stmt::Assign(v(1), v(0)),
            Stmt::Let(v(2), Value::Const(Const::Int(5))),
            Stmt::Assign(v(0), v(2)),
            Stmt::Return(v(1)),
        ];
        let mut settled = body.clone();
        settle(&mut vars, &mut settled, &mut [], &[(v(1), v(0))]);
        assert_eq!(settled, body);
        assert_eq!(vars.len(), 3);
    }

    #[test]
    fn a_write_in_one_branch_counts() {
        // t = x; if c { x = 5 }; return t
        let mut vars = vec![INT, INT, Ty::Bool, INT];
        let body = vec![
            Stmt::Assign(v(1), v(0)),
            Stmt::If {
                cond: v(2),
                then: vec![
                    Stmt::Let(v(3), Value::Const(Const::Int(5))),
                    Stmt::Assign(v(0), v(3)),
                ],
                else_: Vec::new(),
            },
            Stmt::Return(v(1)),
        ];
        let mut settled = body.clone();
        settle(&mut vars, &mut settled, &mut [], &[(v(1), v(0))]);
        assert_eq!(settled, body);
    }

    #[test]
    fn a_bound_the_loop_writes_stays() {
        // end = hi; loop { hi = hi + 1; if counter == end { break } }
        let mut vars = vec![INT, INT, INT, Ty::Bool, INT];
        let body = vec![
            Stmt::Assign(v(1), v(0)),
            Stmt::Loop {
                body: vec![
                    Stmt::Let(v(4), Value::Arith(ArithOp::Add, v(0), v(0), LocId(0))),
                    Stmt::Assign(v(0), v(4)),
                ],
                step: vec![
                    Stmt::Let(v(3), Value::Compare(CmpOp::Eq, v(2), v(1))),
                    Stmt::If {
                        cond: v(3),
                        then: vec![Stmt::Break],
                        else_: Vec::new(),
                    },
                ],
                held: Vec::new(),
                charge: Charge::One,
            },
        ];
        let mut settled = body.clone();
        settle(&mut vars, &mut settled, &mut [], &[(v(1), v(0))]);
        assert_eq!(settled, body);
    }

    #[test]
    fn a_copy_set_again_stays() {
        // t = x; t = 5; return t: `t` is not what `x` holds.
        let mut vars = vec![INT, INT, INT];
        let body = vec![
            Stmt::Assign(v(1), v(0)),
            Stmt::Let(v(2), Value::Const(Const::Int(5))),
            Stmt::Assign(v(1), v(2)),
            Stmt::Return(v(1)),
        ];
        let mut settled = body.clone();
        settle(&mut vars, &mut settled, &mut [], &[(v(1), v(0))]);
        assert_eq!(settled, body);
    }

    #[test]
    fn a_copy_made_each_round_is_dropped() {
        // loop { t = x; c = t < t; x = t } : read before the write.
        let mut vars = vec![INT, INT, Ty::Bool];
        let mut body = vec![Stmt::Loop {
            body: vec![
                Stmt::Assign(v(1), v(0)),
                Stmt::Let(v(2), Value::Compare(CmpOp::Lt, v(1), v(1))),
                Stmt::Assign(v(0), v(1)),
            ],
            step: Vec::new(),
            held: Vec::new(),
            charge: Charge::One,
        }];
        settle(&mut vars, &mut body, &mut [], &[(v(1), v(0))]);
        assert_eq!(vars, vec![INT, Ty::Bool]);
        assert_eq!(
            body,
            vec![Stmt::Loop {
                body: vec![
                    Stmt::Let(v(1), Value::Compare(CmpOp::Lt, v(0), v(0))),
                    Stmt::Assign(v(0), v(0)),
                ],
                step: Vec::new(),
                held: Vec::new(),
                charge: Charge::One,
            }]
        );
    }
}
