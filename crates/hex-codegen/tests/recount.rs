//! The check of the reference counts ([`hex_codegen::recount`], D423) on
//! the programs of the repository: it has nothing to say of them as they
//! are, and finds what is wrong in them once their counts are damaged.

use std::path::Path;

use hex_codegen::ir::{
    show_function, show_stmt, Charge, Const, FuncId, Function, Program, Stmt, Ty, Value, VarId,
};
use hex_codegen::recount::Context;
use hex_codegen::{lower, lower_release};
use hex_syntax::{parse, Severity, SourceFile};
use hex_types::{check, check_main, resolve_program, NoFiles};

mod programs;

/// The counted programs of `text`, as a debug build and a release build
/// have them, or their errors; nothing for a text that is no program on
/// its own.
fn counted(text: &str) -> Option<[Result<Program, String>; 2]> {
    // Only `hex build` has the files a program reads as it is built.
    if !text.contains("pub let main") || text.contains("Fs.embed") {
        return None;
    }
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let mut found = res.diagnostics.iter().chain(&checked.diagnostics);
    if found.any(|d| d.severity == Severity::Error)
        || !check_main(&parsed.module, &res, &checked).is_empty()
    {
        return None;
    }
    let show = |errors: Vec<hex_syntax::Diagnostic>| {
        let errors: Vec<String> = errors.iter().map(|d| d.render(&file)).collect();
        format!("{text}\n{}", errors.join("\n"))
    };
    let made = [
        lower(&file, &parsed.module, &res, &checked).map_err(show),
        lower_release(&file, &parsed.module, &res, &checked).map_err(show),
    ];
    // An error of the program that is found only where the code is made.
    let told = [
        "error: cannot tell which type this is",
        "error: a type here lacks a trait that it needs",
    ];
    let open = |made: &Result<Program, String>| {
        (made.as_ref()).is_err_and(|e| told.iter().any(|error| e.contains(error)))
    };
    (!made.iter().any(open)).then_some(made)
}

/// Runs `work` on each of `items` on `threads` threads, with stacks deep
/// enough for the compiler.
fn on_threads<T: Sync>(threads: usize, items: &[T], work: impl Fn(usize, &T) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            let thread = std::thread::Builder::new().stack_size(256 << 20);
            let run = || loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(item) = items.get(i) else { break };
                work(i, item);
            };
            thread.spawn_scoped(scope, run).expect("a thread starts");
        }
    });
}

#[test]
fn the_programs_of_the_repository_are_counted_right() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let programs = programs::programs(&root);
    let wrong = std::sync::Mutex::new(Vec::new());
    let tried = std::sync::atomic::AtomicUsize::new(0);
    on_threads(3, &programs, |_, text| {
        for result in counted(text).into_iter().flatten() {
            tried.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if let Err(error) = result {
                wrong.lock().unwrap().push(error);
            }
        }
    });
    let wrong = wrong.into_inner().unwrap();
    let tried = tried.into_inner();
    assert!(
        wrong.is_empty(),
        "{} wrong\n{}",
        wrong.len(),
        wrong.join("\n\n")
    );
    assert!(tried > 500, "only {tried} programs were tried");
}

#[test]
fn a_variant_built_and_matched_in_one_function_is_counted_right() {
    // It is no object but a tag and its fields, which are on the stack for
    // some of the tags, and are kept for others.
    let text = r#"
type user = {name: string, age: int}
type point = {x: int, y: int, z: int}
type shape = Point(point) | Pair((int, int)) | Names(array<string>) | Name(string)

let built = (n: int): string => {
  let w: result<string, user> = Error({name: "Ana", age: n})
  switch w {
  | Ok(name) => name
  | Error({name, age}) => `${name} ${age}`
  }
}

let pair = (n: int): int => {
  let w = Pair((n, 2))
  switch w {
  | Point({x, y, z}) => x + y + z
  | Pair((x, y)) => x * y
  | _ => 0
  }
}

let met = (xs: array<int>): option<string> => {
  let w = switch xs {
  | [] => Names(["none"])
  | [x] => Pair((x, x))
  | [x, y] => Point({x, y, z: 0})
  | _ => Name("many")
  }
  switch w {
  | Name(name) => Some(name)
  | _ => Some("few")
  }
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(built(4))
  Console.log(pair(3))
  for xs in [[], [1], [1, 2], [1, 2, 3]] {
    Console.log(met(xs))
  }
  Ok()
}
"#;
    for result in counted(text).expect("the program is right") {
        assert_eq!(result.err(), None);
    }
}

#[test]
fn a_kept_constant_of_one_side_of_a_test_is_no_mistake() {
    // A release build keeps the `Error` that `f` gives and makes it in a
    // function of its own, which knows nothing of the tests around it.
    let text = r#"
type err = Bad | Num(i16, f32)
type err2 = Conv(err) | Plain
impl From<err> for err2 = { let from = e => Conv(e) }
let deep = (x: result<result<result<result<i64, err2>, err>, err2>, err>): result<result<result<result<i64, err2>, err>, err2>, err> => x
let f = (): result<i64, err2> => {
  (try (try (try deep(Error(Num(3i16, 0.5f32))))))
}
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(`${f()}`)
  Ok()
}
"#;
    for result in counted(text).expect("the program is right") {
        assert_eq!(result.err(), None);
    }
}

/// A way to damage a function at one statement: its name, and what it does
/// to the list `stmts` at `at`: the variable whose count is then wrong, if
/// it can do anything there.
type Damage = (
    &'static str,
    fn(&Function, &mut Vec<Stmt>, usize) -> Option<VarId>,
);

fn is_obj(function: &Function, v: &VarId) -> bool {
    function.vars[v.0 as usize] == Ty::Obj
}

/// Removes the statement at `at`, or puts it there twice, if `is` finds
/// the variable it counts.
fn again(
    stmts: &mut Vec<Stmt>,
    at: usize,
    twice: bool,
    is: fn(&Stmt) -> Option<VarId>,
) -> Option<VarId> {
    let v = is(&stmts[at])?;
    if twice {
        stmts.insert(at, stmts[at].clone());
    } else {
        stmts.remove(at);
    }
    Some(v)
}

fn inc(stmt: &Stmt) -> Option<VarId> {
    match stmt {
        Stmt::Inc(v) => Some(*v),
        _ => None,
    }
}

fn dec(stmt: &Stmt) -> Option<VarId> {
    match stmt {
        Stmt::Dec(v) => Some(*v),
        _ => None,
    }
}

fn dec_place(stmt: &Stmt) -> Option<VarId> {
    match stmt {
        Stmt::DecField(v, _) | Stmt::DecElement(v, _) => Some(*v),
        _ => None,
    }
}

fn free(stmt: &Stmt) -> Option<VarId> {
    match stmt {
        Stmt::Free(v, _) => Some(*v),
        _ => None,
    }
}

/// The names a panic or a cancelled task releases at `stmt`.
fn list(stmt: &mut Stmt) -> Option<&mut Vec<VarId>> {
    match stmt {
        Stmt::OnPanic(vars) => Some(vars),
        Stmt::Loop { held, charge, .. } if !held.is_empty() && *charge != Charge::Free => {
            Some(held)
        }
        _ => None,
    }
}

/// Whether something in `stmts` changes what `v` names in place.
fn changes(stmts: &[Stmt], v: VarId) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Store(x, ..)
        | Stmt::StoreElement(x, ..)
        | Stmt::DecField(x, _)
        | Stmt::DecElement(x, _)
        | Stmt::Free(x, _)
        | Stmt::Let(_, Value::Emptied(x, _)) => *x == v,
        Stmt::Let(_, Value::Runtime(symbol, args)) => {
            !symbol.ends_with("_is_unique")
                && !symbol.ends_with("_copy")
                && args.first() == Some(&v)
        }
        Stmt::If { then, else_, .. } => changes(then, v) || changes(else_, v),
        Stmt::Loop { body, step, .. } => changes(body, v) || changes(step, v),
        Stmt::Block { body, .. } => changes(body, v),
        _ => false,
    })
}

const DAMAGES: &[Damage] = &[
    ("drops an inc", |_, stmts, at| again(stmts, at, false, inc)),
    ("doubles an inc", |_, stmts, at| again(stmts, at, true, inc)),
    ("drops a dec", |_, stmts, at| again(stmts, at, false, dec)),
    ("doubles a dec", |_, stmts, at| again(stmts, at, true, dec)),
    ("drops a dec of a place", |_, stmts, at| {
        again(stmts, at, false, dec_place)
    }),
    ("doubles a dec of a place", |_, stmts, at| {
        again(stmts, at, true, dec_place)
    }),
    ("never frees the memory", |_, stmts, at| {
        again(stmts, at, false, free)
    }),
    ("releases before the last use", |_, stmts, at| {
        let v = dec(&stmts[at])?;
        let before = stmts.get(at.checked_sub(1)?)?;
        let Stmt::Let(_, value) = before else {
            return None;
        };
        value.uses().iter().find(|(u, _)| *u == v)?;
        stmts.swap(at - 1, at);
        Some(v)
    }),
    ("takes a reference too late", |_, stmts, at| {
        let v = inc(&stmts[at])?;
        let taken = match stmts.get(at + 1)? {
            // What a call only borrows is held by the caller all the same.
            Stmt::Let(_, Value::Call(..) | Value::Borrow(..)) => false,
            // The new object holds it, and nothing runs in between.
            Stmt::Let(_, Value::Construct { .. }) => false,
            Stmt::Let(_, value) => value.uses().contains(&(v, true)),
            Stmt::Store(_, _, x) | Stmt::StoreElement(_, _, x) => *x == v,
            Stmt::Dec(x) => *x == v,
            _ => false,
        };
        taken.then(|| stmts.swap(at, at + 1))?;
        Some(v)
    }),
    ("reads without a reference", |function, stmts, at| {
        let Stmt::Let(v, value) = &mut stmts[at] else {
            return None;
        };
        let peek = match value {
            Value::Field(x, slot) => Value::Peek(*x, *slot),
            Value::Unbox(x) => Value::Peek(*x, 0),
            Value::Element(x, i) => Value::PeekElement(*x, *i),
            _ => return None,
        };
        is_obj(function, v).then(|| *value = peek)?;
        Some(*v)
    }),
    ("reads with a reference", |function, stmts, at| {
        let Stmt::Let(v, value) = &mut stmts[at] else {
            return None;
        };
        let field = match value {
            Value::Peek(x, slot) => Value::Field(*x, *slot),
            Value::PeekElement(x, i) => Value::Element(*x, *i),
            _ => return None,
        };
        is_obj(function, v).then(|| *value = field)?;
        Some(*v)
    }),
    ("drops the first name of a list", |_, stmts, at| {
        Some(list(&mut stmts[at])?.remove(0))
    }),
    ("drops the last name of a list", |_, stmts, at| {
        list(&mut stmts[at])?.pop()
    }),
    ("doubles a name of a list", |_, stmts, at| {
        let list = list(&mut stmts[at])?;
        list.push(list[0]);
        Some(list[0])
    }),
    ("frees what others may hold", |function, stmts, at| {
        // The answer of the test is thrown away.
        let Stmt::Let(_, value) = &mut stmts[at] else {
            return None;
        };
        let v = match value {
            Value::Runtime(symbol, args) if symbol.ends_with("_is_unique") => args[0],
            _ => return None,
        };
        *value = Value::Const(Const::Bool(true));
        // An array of `()` is copied, and then nothing changes in it.
        changes(&function.body, v).then_some(v)
    }),
    ("releases the fields twice", |_, stmts, at| {
        let v = free(&stmts[at])?;
        dec_place(stmts.get(at.checked_sub(1)?)?)?;
        stmts[at] = Stmt::Dec(v);
        Some(v)
    }),
];

type DamageHead = fn(&mut Function) -> bool;

/// The ways to damage what a function says of its parameters.
const DAMAGED_HEADS: &[(&str, DamageHead)] = &[
    ("drops a parameter from the entry's list", |f| {
        f.entry_cleanup.pop().is_some()
    }),
    ("doubles a parameter of the entry's list", |f| {
        let first = f.entry_cleanup.first().copied();
        f.entry_cleanup.extend(first);
        first.is_some()
    }),
    ("borrows a parameter it owns", |f| {
        let Some(v) = f.entry_cleanup.pop() else {
            return false;
        };
        f.borrowed.push(v);
        true
    }),
    ("owns a parameter it borrows", |f| {
        let Some(v) = f.borrowed.pop() else {
            return false;
        };
        f.entry_cleanup.push(v);
        true
    }),
];

/// How many places of a function each kind of damage is tried at.
const PLACES: usize = 4;

/// Whether nothing runs after `stmts`, but for counting; `ends` says it for
/// the end of the list.
fn cannot_go_on(stmts: &[Stmt], ends: bool) -> bool {
    let next = stmts.iter().find(|stmt| !matches!(stmt, Stmt::Dec(_)));
    next.map_or(ends, |stmt| matches!(stmt, Stmt::Unreachable))
}

/// What [`at_statement`] calls.
type Edit<'a> = dyn FnMut(&mut Vec<Stmt>, usize, bool) -> Option<VarId> + 'a;

/// Calls `edit` with the list the statement number `at` is in, counting
/// nested ones, its place there, and whether the code cannot go on after
/// the list (`ends`). Gives what `edit` did, or nothing when there are not
/// so many.
fn at_statement(
    stmts: &mut Vec<Stmt>,
    at: &mut usize,
    ends: bool,
    edit: &mut Edit,
) -> Option<Option<VarId>> {
    let mut i = 0;
    while i < stmts.len() {
        if *at == 0 {
            return Some(edit(stmts, i, ends));
        }
        *at -= 1;
        // A branch goes on with what comes after its `if`.
        let ends = matches!(stmts[i], Stmt::If { .. }) && cannot_go_on(&stmts[i + 1..], ends);
        let nested: Vec<&mut Vec<Stmt>> = match &mut stmts[i] {
            Stmt::If { then, else_, .. } => vec![then, else_],
            Stmt::Loop { body, step, .. } => vec![body, step],
            Stmt::Block { body, .. } => vec![body],
            _ => Vec::new(),
        };
        for list in nested {
            if let Some(done) = at_statement(list, at, ends, edit) {
                return Some(done);
            }
        }
        i += 1;
    }
    None
}

#[test]
fn damaged_counts_are_found() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut programs = programs::programs(&root);
    programs.retain(|text| text.contains("pub let main"));
    let step = std::env::var("HEX_DAMAGE_STEP").map_or(97, |n| n.parse().unwrap());
    // To look at one program again: a text that only it has.
    if let Ok(text) = std::env::var("HEX_DAMAGE_IN") {
        programs.retain(|program| program.contains(&text));
    }
    let programs: Vec<String> = programs.into_iter().step_by(step).collect();
    // Each function once: the programs share much of the library.
    let seen = std::sync::Mutex::new(std::collections::HashSet::new());
    let missed = std::sync::Mutex::new(Vec::new());
    let counts = std::sync::Mutex::new(std::collections::BTreeMap::new());
    on_threads(3, &programs, |_, text| {
        for program in counted(text).into_iter().flatten().flatten() {
            let context = Context::new(&program);
            for (i, function) in program.functions.iter().enumerate() {
                let id = FuncId(i as u32);
                let shown = show_function(&program, function);
                if !seen.lock().unwrap().insert(shown) {
                    continue;
                }
                for (what, damage) in DAMAGED_HEADS {
                    let mut damaged = function.clone();
                    // Nothing is counted in a function no one calls.
                    if program.uncounted.contains(&id)
                        || function.body == [Stmt::Unreachable]
                        || !damage(&mut damaged)
                    {
                        continue;
                    }
                    let found = context.function(id, &damaged).is_some();
                    let mut counts = counts.lock().unwrap();
                    let (all, ok) = counts.entry(*what).or_insert((0, 0));
                    *all += 1;
                    *ok += usize::from(found);
                    if !found {
                        missed.lock().unwrap().push(format!(
                            "{what} at `v0` in\n{}",
                            show_function(&program, &damaged)
                        ));
                    }
                }
                let looked_at = context.looked_at(id, function);
                let mut damaged = function.clone();
                for (what, damage) in DAMAGES {
                    let (mut n, mut done) = (0, 0);
                    // A few places in each function, as large ones have
                    // hundreds alike.
                    while done < PLACES {
                        let mut line = String::new();
                        let changed = at_statement(
                            &mut damaged.body,
                            &mut n.clone(),
                            false,
                            &mut |stmts, at, ends| {
                                // What is kept where the code cannot go on
                                // is no leak: the branch of a `switch` for
                                // a value that no case is for.
                                if *what == "drops a dec" && cannot_go_on(&stmts[at..], ends) {
                                    return None;
                                }
                                let before = stmts[at].clone();
                                let changed = damage(function, stmts, at);
                                if changed.is_some() {
                                    line = show_stmt(&program, function, &before);
                                }
                                changed
                            },
                        );
                        n += 1;
                        let v = match changed {
                            None => break,
                            Some(None) => continue,
                            Some(Some(v)) => v,
                        };
                        done += 1;
                        let harmless = match looked_at.get(&(n - 1, v)) {
                            // Nothing looks at the count of an immortal
                            // object, and code no path reaches does nothing.
                            None => true,
                            // The answer was always going to be yes.
                            Some(seen) if *what == "frees what others may hold" => !seen.shared,
                            // Another reference keeps the object meanwhile.
                            Some(seen)
                                if *what == "takes a reference too late"
                                    || *what == "releases before the last use" =>
                            {
                                !seen.last
                            }
                            Some(_) => false,
                        };
                        let found = context.function(id, &damaged).is_some();
                        let mut counts = counts.lock().unwrap();
                        let (all, ok) = counts.entry(*what).or_insert((0, 0));
                        *all += 1;
                        *ok += usize::from(found);
                        if !found && !harmless {
                            missed.lock().unwrap().push(format!(
                                "{what} at `{line}` in\n{}",
                                show_function(&program, &damaged)
                            ));
                        }
                        damaged = function.clone();
                    }
                }
            }
        }
    });
    let missed = missed.into_inner().unwrap();
    println!("{:#?}", counts.into_inner().unwrap());
    assert!(
        missed.is_empty(),
        "{} missed\n{}",
        missed.len(),
        missed.join("\n")
    );
}

#[test]
fn values_that_change_places_in_a_loop_are_counted_right() {
    // Each of `x` and `y` is `a`, `b` or `c` after some rounds, and holds a
    // reference of its own; so do `a` and `b` where they are read later.
    let text = r#"
let turned = (a: array<int>, b: array<int>, c: array<int>): array<array<int>> => {
  let mut x = a
  let mut y = b
  for i in 1 to 3 {
    let z = x
    x = y
    y = if i == 2 { c } else { z }
  }
  [x, y]
}

let kept = (a: array<int>, b: array<int>, c: array<int>): array<array<int>> => {
  let mut x = a
  let mut y = b
  for i in 1 to 3 {
    let z = x
    x = y
    y = if i == 2 { c } else { z }
  }
  [x, y, a, b]
}

// `a` is only lent here, and read after; `y` starts as a constant.
let lent = (a: option<string>, n: int): string => {
  let mut x = a
  let mut y = Some("")
  for i in 1 to n {
    let z = x
    x = y
    y = z
  }
  a ?? "none"
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(turned([1], [2], [3]))
  Console.log(kept([1], [2], [3]))
  Console.log(lent(Some("a"), 3))
  Ok()
}
"#;
    for result in counted(text).expect("the program is right") {
        assert_eq!(result.err(), None);
    }
}

#[test]
fn what_is_read_from_a_variable_before_a_loop_changes_it() {
    // `v` starts as `x.r`, whose array the loop goes over, and `v` is a copy
    // of its own after the first change: `x` holds the array to the end.
    let text = r#"type inner = {mut a: int, mut xs: array<string>}
type outer = {mut r: inner, s: string}

let changed = (x: outer): inner => {
  let mut v = x.r
  for e in x.r.xs {
    let _ = v.xs->Array.shift
    v.a = v.a + String.length(e)
  }
  v
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(changed({r: {a: 1, xs: ["ab", "cde"]}, s: "s"}))
  Ok()
}
"#;
    for built in counted(text).expect("the program is right") {
        built.unwrap();
    }
}
