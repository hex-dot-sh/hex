//! One function in place of several that are the same, for WebAssembly,
//! where every byte is downloaded.
//!
//! A generic function is compiled once for each type it is used with, and
//! most types are stored alike: `Map.set` for an `int` and any object is
//! the same code each time, and a program with five islands had five of
//! everything that runs one. Two functions are the same when their
//! statements are, and what those call is the same in turn. So all are
//! first taken as the same as those with equal statements, whatever they
//! call, and then told apart by what they call until nothing changes:
//! functions that call each other in a circle are merged too.
//!
//! It runs before anything is put in place of its calls, so that the
//! passes after it have less to do, and again after the references are
//! counted, since those passes make copies of their own. A native build
//! keeps its functions, whose names a profile and a stack trace show.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use crate::ir::{Charge, FuncId, Function, LocId, Program, Stmt, Value};

/// Makes every use of a function that is the same as one before it a use
/// of that one. What is left over is not called, and has no body.
/// `uncounted` are the functions that count their references themselves.
pub fn merge(program: &mut Program, uncounted: &HashSet<FuncId>) {
    let places = places(program);
    let mut kinds: HashMap<String, usize> = HashMap::new();
    let mut calls: Vec<Vec<FuncId>> = Vec::with_capacity(program.functions.len());
    // The class of each function, by index.
    let mut class: Vec<usize> = Vec::with_capacity(program.functions.len());
    for (i, function) in program.functions.iter().enumerate() {
        let (text, to) = shape(function, &places, uncounted.contains(&FuncId(i as u32)));
        let next = kinds.len();
        class.push(*kinds.entry(text).or_insert(next));
        calls.push(to);
    }
    let mut count = kinds.len();
    loop {
        let mut finer: HashMap<(usize, Vec<usize>), usize> = HashMap::new();
        let next: Vec<usize> = (class.iter().zip(&calls))
            .map(|(own, to)| {
                let key = (*own, to.iter().map(|f| class[f.0 as usize]).collect());
                let next = finer.len();
                *finer.entry(key).or_insert(next)
            })
            .collect();
        class = next;
        // Classes are only ever split, so as many are the same ones.
        if finer.len() == count {
            break;
        }
        count = finer.len();
    }
    let mut first: Vec<Option<FuncId>> = vec![None; count];
    let kept: Vec<FuncId> = (class.iter().enumerate())
        .map(|(i, class)| *first[*class].get_or_insert(FuncId(i as u32)))
        .collect();
    for (i, function) in program.functions.iter_mut().enumerate() {
        if kept[i] != FuncId(i as u32) {
            function.body = vec![Stmt::Unreachable];
            continue;
        }
        each_id(&mut function.body, &mut |id| {
            if let Id::Function(f) = id {
                *f = kept[f.0 as usize];
            }
        });
    }
}

/// The first of the locations equal to each: lowering adds one for every
/// instance of a function.
fn places(program: &Program) -> Vec<LocId> {
    let mut first = HashMap::new();
    (program.locations.iter().enumerate())
        .map(|(i, at)| *(first.entry((&at.file, at.line, at.col))).or_insert(LocId(i as u32)))
        .collect()
}

/// All of a function but its name and what it calls, as a text, and what
/// it calls, in order.
fn shape(function: &Function, places: &[LocId], uncounted: bool) -> (String, Vec<FuncId>) {
    let Function {
        name: _,
        export,
        conv,
        params,
        ret,
        vars,
        body,
        entry_cleanup,
        borrowed,
        parts,
    } = function;
    let mut body = body.clone();
    let mut calls = Vec::new();
    each_id(&mut body, &mut |id| match id {
        Id::Function(f) => calls.push(std::mem::replace(f, FuncId(0))),
        Id::Location(at) => *at = places[at.0 as usize],
    });
    let mut text = String::new();
    // An exported name is one function's.
    let head = (export, conv, params, ret, vars, entry_cleanup, borrowed);
    write!(text, "{head:?} {parts:?} {uncounted} {body:?}").expect("writing to a string");
    (text, calls)
}

enum Id<'a> {
    Function(&'a mut FuncId),
    Location(&'a mut LocId),
}

/// Calls `f` with every function and location that `stmts` name.
fn each_id(stmts: &mut [Stmt], f: &mut impl FnMut(Id)) {
    for stmt in stmts {
        match stmt {
            Stmt::Let(_, value) => match value {
                Value::Call(to, _) | Value::Borrow(to, _) | Value::FuncAddr(to) => {
                    f(Id::Function(to));
                }
                Value::Construct {
                    drop: Some(drop), ..
                } => f(Id::Function(drop)),
                Value::Arith(_, _, _, at) | Value::Neg(_, at) => f(Id::Location(at)),
                _ => {}
            },
            Stmt::Panic(_, at) => f(Id::Location(at)),
            Stmt::If { then, else_, .. } => {
                each_id(then, f);
                each_id(else_, f);
            }
            Stmt::Loop {
                body, step, charge, ..
            } => {
                if let Charge::Chunks(chunks) = charge {
                    f(Id::Location(&mut chunks.at));
                }
                each_id(body, f);
                each_id(step, f);
            }
            Stmt::Block { body, .. } => each_id(body, f),
            _ => {}
        }
    }
}
