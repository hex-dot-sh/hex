//! The units a `--release` build compiles a program in (D383).
//!
//! LLVM compiles one module on one thread, and its result can be kept only
//! as a whole. So a large program is cut into units, each a module of its
//! own: they are compiled at the same time, and one whose module is as it
//! was in the last build comes from the cache. A program smaller than
//! [`Limits::least`] is one unit, compiled as it always was.
//!
//! - **What goes together:** the functions of one Hex module. A function
//!   that only functions of one other module refer to, such as the copy of
//!   `Array.map` for one closure, goes with those.
//! - **Where the cuts are** depends on the functions only, never on how
//!   many threads there are, so a build gives the same program on every
//!   machine. A cut comes after a function whose name's hash says so, not
//!   after every so many: a function added or removed moves the cuts near
//!   it, and the units after it stay as they were.
//! - **What a cut costs:** LLVM does not see into another unit. So a unit
//!   also has copies of the small functions it calls in others, for LLVM
//!   to put in place of the calls; it writes no code for the copies.
//! - **Names:** a symbol does not hold the function's index, which changes
//!   when any function before it comes or goes. Functions of the same name
//!   are numbered among themselves.

use std::collections::{HashMap, HashSet};

use crate::inline::each_stmt;
use crate::ir::{Conv, Function, Program, Stmt, Value};
use crate::room::Room;
use crate::target::Os;

/// How large units are, in statements of the IR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The size from which a unit may end.
    pub least: usize,
    /// The largest function copied into a unit that calls it.
    pub copy: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        // Measured on programs of 20,000 lines (D383): copies of up to 40
        // statements made LLVM work 13% more than those of up to 12, for
        // programs that ran no faster.
        Limits {
            least: 6000,
            copy: 12,
        }
    }
}

/// How many calls deep functions are copied into a unit.
const COPY_DEPTH: usize = 3;

/// One in how many functions a unit may end after, once it is large
/// enough, inside a Hex module.
const CUT: u64 = 16;

/// Part of a program that is compiled by itself: functions by index, in
/// ascending order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unit {
    /// The functions whose code the unit has.
    pub owned: Vec<usize>,
    /// Those of other units it has for LLVM to inline.
    pub copies: Vec<usize>,
}

/// How a program is cut.
#[derive(Clone, Debug)]
pub struct Units {
    pub units: Vec<Unit>,
    /// The symbol of each function.
    pub symbols: Vec<String>,
    /// Whether a unit refers to the function without owning it, so that
    /// its symbol must be seen outside its own unit.
    pub shared: Vec<bool>,
    /// The unit that has the C `main`, the storage of the top-level values
    /// and the coverage counters.
    pub main: usize,
    /// The room for tail calls, for a target where they need it: see
    /// [`Units::with_room`].
    pub room: Option<Room>,
}

/// The symbol of each function of `program` in a `--release` build:
/// `hx<n>_<name>`, the `n`th function of that name.
pub fn symbols(program: &Program) -> Vec<String> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    (program.functions.iter())
        .map(|function| match function.export {
            Some(symbol) => symbol.to_string(),
            None => {
                let clean = plain_name(&function.name);
                let n = seen.entry(clean.clone()).or_default();
                let symbol = format!("hx{n}_{clean}");
                *n += 1;
                symbol
            }
        })
        .collect()
}

/// `name` with `_` for all but ASCII letters and digits.
pub(crate) fn plain_name(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

impl Units {
    /// The whole program as one unit.
    pub fn whole(program: &Program) -> Units {
        let count = program.functions.len();
        Units {
            units: vec![Unit {
                owned: (0..count).collect(),
                copies: Vec::new(),
            }],
            symbols: symbols(program),
            shared: vec![false; count],
            main: 0,
            room: None,
        }
    }

    /// These units with the room that the functions of `program` need for
    /// their tail calls when it is for `os`: only Windows (D461).
    pub fn with_room(mut self, program: &Program, os: Os) -> Units {
        self.room = (os == Os::Windows).then(|| Room::of(program));
        self
    }

    /// Cuts `program` into units.
    pub fn of(program: &Program, limits: Limits) -> Units {
        let functions = &program.functions;
        let sizes: Vec<usize> = functions.iter().map(size).collect();
        let mut whole = Units::whole(program);
        if sizes.iter().sum::<usize>() < 2 * limits.least {
            return whole;
        }
        let references: Vec<Vec<usize>> = functions.iter().map(references).collect();
        let homes = homes(functions, &references);
        let mut order: Vec<usize> = (0..functions.len()).collect();
        order.sort_by_key(|&i| (homes[i], i));

        let mut units = Vec::new();
        let mut owned = Vec::new();
        let mut filled = 0;
        for (at, &i) in order.iter().enumerate() {
            owned.push(i);
            filled += sizes[i];
            let Some(&next) = order.get(at + 1) else {
                break;
            };
            let ends = homes[next] != homes[i] || hash(&whole.symbols[i]).is_multiple_of(CUT);
            if filled >= 4 * limits.least || (filled >= limits.least && ends) {
                units.push(std::mem::take(&mut owned));
                filled = 0;
            }
        }
        units.push(owned);

        let mut unit_of = vec![0; functions.len()];
        for (unit, owned) in units.iter_mut().enumerate() {
            owned.sort_unstable();
            for &i in owned.iter() {
                unit_of[i] = unit;
            }
        }
        whole.main = (functions.iter())
            .position(|f| f.export == Some("hex_main"))
            .map_or(0, |i| unit_of[i]);
        whole.units = (units.into_iter().enumerate())
            .map(|(unit, owned)| {
                let small = |i: usize| {
                    unit_of[i] != unit
                        && sizes[i] <= limits.copy
                        && functions[i].conv == Conv::Hex
                        && functions[i].export.is_none()
                };
                let copies = copies(functions, &owned, small);
                Unit { owned, copies }
            })
            .collect();
        for (unit, part) in whole.units.iter().enumerate() {
            for &i in part.owned.iter().chain(&part.copies) {
                for &to in &references[i] {
                    whole.shared[to] |= unit_of[to] != unit;
                }
            }
            // A copy is of a function that is there.
            for &i in &part.copies {
                whole.shared[i] = true;
            }
        }
        whole
    }
}

/// How many statements `function` has, nested ones too.
fn size(function: &Function) -> usize {
    let mut size = 1;
    each_stmt(&function.body, &mut |_| size += 1);
    size
}

/// The functions `function` refers to: those it calls, takes the address
/// of, or gives an object to release it.
fn references(function: &Function) -> Vec<usize> {
    let mut found = Vec::new();
    each_stmt(&function.body, &mut |stmt| {
        if let Stmt::Let(
            _,
            Value::Call(to, _)
            | Value::Borrow(to, _)
            | Value::FuncAddr(to)
            | Value::Construct { drop: Some(to), .. },
        ) = stmt
        {
            found.push(to.0 as usize);
        }
    });
    found.sort_unstable();
    found.dedup();
    found
}

/// The Hex module each function goes with: its own, or the one all that
/// refer to it go with.
fn homes<'a>(functions: &'a [Function], references: &[Vec<usize>]) -> Vec<&'a str> {
    let mut homes: Vec<&str> = (functions.iter())
        .map(|f| f.name.split(['.', '<', ' ']).next().unwrap_or(""))
        .collect();
    let mut referrers = vec![Vec::new(); functions.len()];
    for (from, to) in references.iter().enumerate() {
        for &to in to {
            if to != from {
                referrers[to].push(from);
            }
        }
    }
    // A copy for a closure calls that closure's code, which goes with it
    // in the next round.
    for _ in 0..3 {
        let last = homes.clone();
        for (i, from) in referrers.iter().enumerate() {
            let mut from = from.iter().map(|&f| last[f]);
            if let Some(home) = from.next() {
                if from.all(|other| other == home) {
                    homes[i] = home;
                }
            }
        }
    }
    homes
}

/// The functions `small` allows that `owned` call, that those call, and so
/// on, [`COPY_DEPTH`] deep.
fn copies(functions: &[Function], owned: &[usize], small: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut found = HashSet::new();
    let mut last = owned.to_vec();
    for _ in 0..COPY_DEPTH {
        let mut next = Vec::new();
        for &i in &last {
            each_stmt(&functions[i].body, &mut |stmt| {
                if let Stmt::Let(_, Value::Call(to, _) | Value::Borrow(to, _)) = stmt {
                    let to = to.0 as usize;
                    if small(to) && found.insert(to) {
                        next.push(to);
                    }
                }
            });
        }
        last = next;
    }
    let mut found: Vec<usize> = found.into_iter().collect();
    found.sort_unstable();
    found
}

/// FNV-1a, the same on every machine and in every version of Rust.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Const, FuncId, Ty, VarId};

    /// A function `name` of `size` statements that calls `calls`.
    fn function(name: &str, size: usize, calls: &[usize]) -> Function {
        let v = VarId(0);
        let mut body: Vec<Stmt> = (calls.iter())
            .map(|&to| Stmt::Let(v, Value::Call(FuncId(to as u32), Vec::new())))
            .collect();
        while body.len() + 2 < size {
            body.push(Stmt::Let(v, Value::Const(Const::Unit)));
        }
        body.push(Stmt::Return(v));
        Function {
            name: name.to_string(),
            export: None,
            conv: Conv::Hex,
            params: Vec::new(),
            ret: Ty::Unit,
            vars: vec![Ty::Unit],
            body,
            entry_cleanup: Vec::new(),
            borrowed: Vec::new(),
            parts: Vec::new(),
        }
    }

    fn program(functions: Vec<Function>) -> Program {
        Program {
            functions,
            ..Program::default()
        }
    }

    const LIMITS: Limits = Limits {
        least: 100,
        copy: 10,
    };

    /// Ten modules of five functions, 30 statements each, all called by
    /// `Main.main`.
    fn modules() -> Vec<Function> {
        let mut functions = Vec::new();
        for module in 0..10 {
            for f in 0..5 {
                functions.push(function(&format!("M{module}.f{f}"), 30, &[]));
            }
        }
        let all: Vec<usize> = (0..functions.len()).collect();
        // Two that refer to each keep it where it is.
        for name in ["Main.main", "Other.all"] {
            let mut f = function(name, 60, &all);
            f.export = (name == "Main.main").then_some("hex_main");
            functions.push(f);
        }
        functions
    }

    /// The names of the functions each unit owns.
    fn names(program: &Program, units: &Units) -> Vec<Vec<String>> {
        (units.units.iter())
            .map(|unit| {
                (unit.owned.iter())
                    .map(|&i| program.functions[i].name.clone())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_small_program_is_one_unit() {
        let program = program(vec![
            function("Main.main", 90, &[1]),
            function("Main.f", 90, &[]),
        ]);
        let units = Units::of(&program, LIMITS);
        assert_eq!(units.units.len(), 1);
        assert_eq!(units.units[0].owned, [0, 1]);
        assert_eq!(units.shared, [false, false]);
    }

    #[test]
    fn every_function_is_owned_once_and_modules_stay_together() {
        let program = program(modules());
        let units = Units::of(&program, LIMITS);
        assert!(units.units.len() > 5, "{units:?}");
        let mut owned: Vec<usize> = units.units.iter().flat_map(|u| u.owned.clone()).collect();
        owned.sort_unstable();
        assert_eq!(owned, (0..program.functions.len()).collect::<Vec<_>>());
        // `main` is in the unit that says so.
        let main = program.functions.len() - 2;
        assert!(units.units[units.main].owned.contains(&main));
        // What `Main.main` and `Other.all` call is seen outside its unit,
        // unless both are in it.
        for i in 0..main {
            let unit = units.units.iter().find(|u| u.owned.contains(&i)).unwrap();
            let alone = unit.owned.contains(&main) && unit.owned.contains(&(main + 1));
            assert_eq!(units.shared[i], !alone, "{}", program.functions[i].name);
        }
        assert!(!units.shared[main + 1], "nothing refers to `Other.all`");
    }

    #[test]
    fn a_new_function_leaves_the_other_units_as_they_were() {
        let before = program(modules());
        let mut functions = modules();
        // First in the program, so every index changes.
        for function in &mut functions {
            for stmt in &mut function.body {
                if let Stmt::Let(_, Value::Call(to, _)) = stmt {
                    to.0 += 1;
                }
            }
        }
        functions.insert(0, function("M4.new", 30, &[]));
        let after = program(functions);
        let old = names(&before, &Units::of(&before, LIMITS));
        let new = names(&after, &Units::of(&after, LIMITS));
        let changed = new.iter().filter(|unit| !old.contains(unit)).count();
        assert!(changed <= 2, "{changed} units changed:\n{old:?}\n{new:?}");
        // Nor does it change a symbol.
        assert_eq!(symbols(&before)[..], symbols(&after)[1..]);
    }

    #[test]
    fn small_functions_are_copied_where_they_are_called() {
        let program = program(vec![
            function("A.main", 150, &[2, 3]),
            function("C.other", 20, &[2, 3]),
            function("B.small", 5, &[4]),
            function("B.large", 150, &[4]),
            function("B.deeper", 5, &[]),
        ]);
        let units = Units::of(&program, LIMITS);
        let a = (units.units.iter()).find(|u| u.owned.contains(&0)).unwrap();
        assert!(!a.owned.contains(&2));
        assert_eq!(a.copies, [2, 4], "not the large one");
    }

    #[test]
    fn a_function_only_one_module_refers_to_goes_with_it() {
        let program = program(vec![
            function("A.main", 150, &[1]),
            function("Z.map (for A.main)", 20, &[2]),
            function("Y.code", 20, &[]),
            function("Z.other", 150, &[]),
        ]);
        let units = Units::of(&program, LIMITS);
        assert_eq!(units.units[0].owned, [0, 1, 2]);
    }

    #[test]
    fn functions_of_one_name_get_symbols_of_their_own() {
        let mut main = function("Main.main", 5, &[]);
        main.export = Some("hex_main");
        let program = program(vec![
            function("M.f<int>", 5, &[]),
            main,
            function("M.f(int)", 5, &[]),
        ]);
        assert_eq!(
            symbols(&program),
            ["hx0_M_f_int_", "hex_main", "hx1_M_f_int_"]
        );
    }
}
