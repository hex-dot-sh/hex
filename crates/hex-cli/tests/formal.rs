//! `Formal` (stdlib §7, D267, FV3–FV5): `Formal.verify` with its four kinds
//! of rules, `problems`, `bounds`, `replay`, `paths`, and the texts of
//! `table`, `diagram` and `page`, run by `hex test` on a small model of a
//! door. One package checks what the reports hold, test by test; another
//! prints them, one test only, so that the text is in one order; a third
//! writes the drawings as golden files. The last test runs `hex test` in
//! the two examples of `examples/formal/` (FV6) with both backends.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;

/// Builds `libhex_runtime.a` next to the `hex` binary, where `hex build`
/// looks for it, once for all tests.
fn runtime() {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let status = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "-p", "hex-runtime"])
            .status()
            .expect("cargo runs");
        assert!(status.success(), "building the runtime failed");
    });
}

/// What `hex test` did.
struct Run {
    status: i32,
    stdout: String,
    stderr: String,
}

/// A new package `name` in a fresh directory, with `files`.
fn package(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hex-formal-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("hex.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nhex = \"0.1\"\n"),
    )
    .unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

/// `hex test` in the package `dir`, with every release checked; the time on
/// the package's line is written `<t>`.
fn hex_test(dir: &Path) -> Run {
    hex_test_with(dir, &[])
}

/// `hex test` with `args`, as `hex_test`.
fn hex_test_with(dir: &Path, args: &[&str]) -> Run {
    runtime();
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("test")
        .args(args)
        .current_dir(dir)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| match line.rsplit_once("  ") {
            Some((before, time)) if time.ends_with('s') && line.starts_with(['o', 'F']) => {
                format!("{before}  <t>\n")
            }
            _ => format!("{line}\n"),
        })
        .collect();
    Run {
        status: output.status.code().unwrap_or(-1),
        stdout,
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

const MAIN: &str = "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n";

/// A door that opens, shuts, locks and unlocks, and counts how often it was
/// opened. `stepWith(true, ...)` has two bugs: it locks an open door, and
/// opens a locked one. A kick is never accepted.
const DOOR: &str = r#"pub type t = {shut: bool, locked: bool, opens: int}

pub type action = Open | Close | Lock | Unlock | Kick(int)

pub type error = Locked | NotShut | AlreadyOpen | AlreadyShut | NotLocked | Never

pub let make = (): t => {shut: true, locked: false, opens: 0}

pub let stepWith = (bug: bool, d: t, a: action): result<t, error> =>
  switch a {
  | Open if d.locked && !bug => Error(Locked)
  | Open if !d.shut => Error(AlreadyOpen)
  | Open => Ok({...d, shut: false, opens: d.opens + 1})
  | Close if d.shut => Error(AlreadyShut)
  | Close => Ok({...d, shut: true})
  | Lock if !d.shut && !bug => Error(NotShut)
  | Lock => Ok({...d, locked: true})
  | Unlock if !d.locked => Error(NotLocked)
  | Unlock => Ok({...d, locked: false})
  | Kick(_) => Error(Never)
  }

pub let step = (d: t, a: action): result<t, error> => stepWith(false, d, a)

pub let buggy = (d: t, a: action): result<t, error> => stepWith(true, d, a)
"#;

/// The rules and the world both packages check.
const WORLD: &str = r#"let actions = [Open, Close, Lock, Unlock, Kick(1), Kick(2)]

let lockedIsShut = ("a locked door is shut", (d: t) => !d.locked || d.shut)

let opensUnlocked = (
  "only an unlocked door opens",
  (d: t, a: action, r: result<t, error>) =>
    switch (a, r) {
    | (Open, Ok(_)) => !d.locked
    | _ => true
    },
)

let fewOpens = (d: t) => d.opens < 3

// The status the drawings use: many states share one.
let status = (d: t) => if d.shut { "Shut" } else { "Open" }

// The rule, kind, length and trace of each problem.
let found = (r: Formal.report<t, action, error>) =>
  Formal.problems(r)->Array.map(p => (p.rule, p.kind, p.steps, p.trace))
"#;

const CHECKS: &str = r#"
let testACorrectDoorHasNoProblems = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("the door can be locked", d => d.locked)],
    ~reachMove=[
      ("a locked door unlocks", (d, a, r) => d.locked && a == Unlock && Result.isOk(r)),
    ],
    ~within=fewOpens,
  )
  Test.equal(Formal.problems(report), [])
  // The states with 3 opens are checked but not expanded: one, of 9.
  Test.equal(
    Formal.bounds(report),
    {
      states: 9,
      steps: 48,
      depth: 5,
      levels: [1, 2, 1, 2, 1, 2],
      complete: true,
      maxDepth: None,
      maxStates: 1000000,
      neverAccepted: ["Kick"],
    },
  )
}

let testEachBrokenRuleOnceWithItsShortestTrace = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step=buggy,
    // A name in both lists is one rule.
    ~always=[lockedIsShut, ("only an unlocked door opens", _ => true)],
    ~moves=[opensUnlocked],
    ~within=fewOpens,
  )
  Test.equal(
    found(report),
    [
      ("only an unlocked door opens", Formal.Move, 2, ["Lock", "Open"]),
      ("a locked door is shut", Formal.Always, 2, ["Open", "Lock"]),
    ],
  )
  let problems = Formal.problems(report)
  Test.equal(problems[0].state, "{shut: true, locked: true, opens: 0}")
  Test.equal(problems[1].state, "{shut: false, locked: true, opens: 1}")
}

let testARuleInBothListsReportsItsShorterTrace = () => {
  // The step part breaks first in the search (Open, then Close: 2 steps),
  // the state part in a state met later but nearer (Lock: 1 step).
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[("tidy", d => !d.locked)],
    ~moves=[("tidy", (d, a, _) => !(a == Close && !d.shut))],
    ~within=fewOpens,
  )
  Test.equal(found(report), [("tidy", Formal.Always, 1, ["Lock"])])
}

let testAStepRuleSeesRejectedSteps = () => {
  let kicks = (_: t, a: action, r: result<t, error>) =>
    switch a {
    | Kick(_) => Result.isOk(r)
    | _ => true
    }
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~moves=[("a kick is accepted", kicks)],
    ~within=fewOpens,
  )
  Test.equal(found(report), [("a kick is accepted", Formal.Move, 1, ["Kick(1)"])])
  Test.equal(
    Formal.problems(report)[0].message,
    "rule \"a kick is accepted\" is broken by step 1, which was rejected with Never:\n    1. Kick(1)\n    state before it: {shut: true, locked: false, opens: 0}",
  )
}

let testAWitnessNeverReached = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~reach=[("opened three times", d => d.opens == 3), ("open", d => !d.shut)],
    ~within=d => d.opens < 2,
  )
  Test.equal(found(report), [("opened three times", Formal.Reach, 0, [])])
  Test.equal(
    Formal.problems(report)[0].message,
    "witness \"opened three times\" is never reached: it is false in every reachable state within ~within",
  )
}

let testAStepWitnessNeverReached = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~reachMove=[
      ("a kick is accepted", (_, a, r) => a == Kick(1) && Result.isOk(r)),
      ("a locked door unlocks", (d, a, r) => d.locked && a == Unlock && Result.isOk(r)),
    ],
    ~maxDepth=3,
  )
  Test.equal(found(report), [("a kick is accepted", Formal.ReachMove, 0, [])])
  Test.equal(
    Formal.problems(report)[0].message,
    "witness \"a kick is accepted\" never happens: it is false for every step from every state up to 3 steps",
  )
}

let testPanicsAreProblemsWithTheirTrace = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step=(d, a) =>
      if a == Close && d.opens == 1 { panic("no closing") } else { step(d, a) },
    ~always=[
      ("unlocked", d => if d.locked { panic("locked") } else { true }),
      lockedIsShut,
    ],
  )
  Test.equal(
    found(report),
    [
      ("step", Formal.Panic, 2, ["Open", "Close"]),
      ("unlocked", Formal.Panic, 1, ["Lock"]),
    ],
  )
  // The run went on: a step that panicked is taken as rejected.
  Test.equal(Formal.bounds(report).states, 3)
  Test.equal(Formal.bounds(report).complete, true)
}

let testMaxDepthChecksEveryStateUpToIt = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[lockedIsShut],
    ~maxDepth=2,
  )
  Test.equal(Formal.problems(report), [])
  let b = Formal.bounds(report)
  Test.equal((b.states, b.steps, b.depth, b.levels), (4, 18, 2, [1, 2, 1]))
  Test.equal((b.complete, b.maxDepth), (false, Some(2)))
}

let testMaxStatesFailsAndSaysHowDeep = () => {
  let report = Formal.verify(~init=make(), ~actions, ~step, ~maxStates=4)
  Test.equal(found(report), [("~maxStates", Formal.TooManyStates, 0, [])])
  Test.equal(
    Formal.problems(report)[0].message,
    "stopped at ~maxStates=4 states: every state up to 2 steps was checked, but not every reachable state. Shrink the world (fewer actions or values, or a tighter ~within), raise ~maxStates, or pass ~maxDepth=2 to check every state up to 2 steps",
  )
  let b = Formal.bounds(report)
  Test.equal((b.states, b.depth, b.complete, b.maxStates), (4, 2, false, 4))
}

let testCanonMakesStatesOne = () => {
  // Without the count of opens the door has three states, and no
  // `~within` is needed; the rules see the states `~canon` returns.
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[("opens forgotten", d => d.opens == 0)],
    ~canon=d => {...d, opens: 0},
  )
  Test.equal(Formal.problems(report), [])
  let b = Formal.bounds(report)
  Test.equal((b.states, b.levels, b.complete), (3, [1, 2], true))
}

let testAlwaysReachFindsADeadEnd = () => {
  // A door that, once locked, never unlocks: it can never open again.
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step=(d, a) => if d.locked && a == Unlock { Error(Never) } else { step(d, a) },
    ~always=[lockedIsShut],
    ~alwaysReach=[("can be opened", d => !d.shut)],
    ~within=fewOpens,
  )
  Test.equal(found(report), [("can be opened", Formal.AlwaysReach, 1, ["Lock"])])
  Test.equal(
    Formal.problems(report)[0].message,
    "rule \"can be opened\" is broken after 1 step: from this state no state where it is true can be reached:\n    1. Lock\n    state: {shut: true, locked: true, opens: 0}",
  )
}

let testAlwaysReachHolds = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~alwaysReach=[("can be opened", d => !d.shut), ("can be locked", d => d.locked)],
    ~within=fewOpens,
  )
  Test.equal(Formal.problems(report), [])
}

let testAlwaysReachKnowsItsBounds = () => {
  let neverOpened = ("never opened", (d: t) => d.opens == 0)
  // Every state is expanded (opens are counted up to 1): once opened, no
  // door gets back to 0 opens.
  let all = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~alwaysReach=[neverOpened],
    ~canon=d => if d.opens > 1 { {...d, opens: 1} } else { d },
  )
  Test.equal(found(all), [("never opened", Formal.AlwaysReach, 1, ["Open"])])
  // A state not expanded may have steps back nobody tried: no alarm.
  let deep = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~alwaysReach=[neverOpened],
    ~maxDepth=1,
  )
  Test.equal(Formal.problems(deep), [])
  let within = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~alwaysReach=[neverOpened],
    ~within=d => d.opens < 1,
  )
  Test.equal(Formal.problems(within), [])
  // A step to a state `~maxStates` left out is one nobody followed.
  let stopped = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~alwaysReach=[neverOpened],
    ~maxStates=2,
  )
  Test.equal(found(stopped), [("~maxStates", Formal.TooManyStates, 0, [])])
}

let testReplayToTheEndAndToARejection = () => {
  Test.equal(
    Formal.replay(~init=make(), ~step, ~actions=[Open, Close, Lock]),
    Ok({shut: true, locked: true, opens: 1}),
  )
  switch Formal.replay(~init=make(), ~step, ~actions=[Open, Close, Lock, Open]) {
  | Ok(d) => Test.fatal(`accepted: ${d}`)
  | Error(r) =>
    Test.equal(
      (r.at, r.state, r.action, r.error),
      (4, {shut: true, locked: true, opens: 1}, Open, Locked),
    )
  }
}

let constructorOf = (a: action) => `${a}`->String.split("(")[0]

let testPathsTakeEveryMoveOfTheTable = () => {
  let report = Formal.verify(~init=make(), ~actions, ~step, ~within=fewOpens)
  let mut taken = []
  for path in Formal.paths(report, ~status) {
    let mut d = make()
    for a in path {
      switch step(d, a) {
      | Ok(next) => {
        taken->Array.push(`${status(d)} ${constructorOf(a)} ${status(next)}`)
        d = next
      }
      | Error(e) => Test.fatal(`${path}: ${a} was rejected with ${e}`)
      }
    }
  }
  // The moves of the table: each status after `to` in a cell.
  let columns = ["Open", "Close", "Lock", "Unlock", "Kick"]
  let mut moves = []
  for line in Formal.table(report, ~status)->String.split("\n") {
    if line->String.startsWith("| ") && !line->String.startsWith("| |") {
      let cells = line->String.slice(2, String.length(line) - 2)->String.split(" | ")
      for c in 1 to cells->Array.length - 1 {
        for group in cells[c]->String.split("; ") {
          if group->String.startsWith("to ") {
            for after in group->String.slice(3, String.length(group))->String.split(", ") {
              moves->Array.push(`${cells[0]} ${columns[c - 1]} ${after}`)
            }
          }
        }
      }
    }
  }
  Test.equal(moves->Array.length, 4)
  Test.equal(Set.fromArray(taken), Set.fromArray(moves))
}
"#;

#[test]
fn formal_verify_finds_what_it_should() {
    let checks = format!("{WORLD}{CHECKS}");
    let dir = package(
        "formal",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", DOOR),
            ("src/door.test.hex", &checks),
        ],
    );
    let run = hex_test(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    // A panic `verify` caught writes nothing to standard error.
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert!(
        run.stdout.ends_with("ok    formal  15 tests  <t>\n"),
        "{}",
        run.stdout
    );
}

const REPORT: &str = r#"
let testReport = () => {
  let _ = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("the door can be locked", d => d.locked)],
    ~within=fewOpens,
  )
  let _ = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[lockedIsShut],
    ~maxDepth=2,
  )
  let _ = Formal.verify(~init=make(), ~actions, ~step, ~maxStates=4)
  let _ = Formal.verify(
    ~init=make(),
    ~actions,
    ~step=(d, a) => if d.locked && a == Unlock { Error(Never) } else { step(d, a) },
    ~alwaysReach=[("can be opened", d => !d.shut), ("can be shut", d => d.shut)],
    ~within=fewOpens,
  )
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step=(d, a) => if a == Close && d.opens == 2 { panic("stuck") } else { buggy(d, a) },
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("opened three times", d => d.opens == 3)],
    ~reachMove=[("a kick is accepted", (_, a, r) => a == Kick(1) && Result.isOk(r))],
    ~within=fewOpens,
  )
  Test.equal(found(report), [])
}
"#;

#[test]
fn formal_verify_prints_its_bounds_and_problems() {
    let tests = format!("{WORLD}{REPORT}");
    let dir = package(
        "formal-report",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", DOOR),
            ("src/door.test.hex", &tests),
        ],
    );
    let run = hex_test(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 1, "{}", run.stdout);
    insta::assert_snapshot!(run.stdout);
}

const DRAWINGS: &str = r#"
let testDrawings = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("the door can be locked", d => d.locked)],
    ~alwaysReach=[("can be opened", d => !d.shut)],
    ~within=fewOpens,
  )
  Test.golden("door.table", Formal.table(report, ~status))
  Test.golden("door.diagram", Formal.diagram(report, ~status))
  // Only some actions: a table and a diagram per actor, say.
  let only = (a: action) => a == Open || a == Close
  Test.golden("door.only.table", Formal.table(report, ~status, ~only))
  Test.golden("door.only.diagram", Formal.diagram(report, ~status, ~only))
  Test.golden("door.page", Formal.page(report, ~title="Door", ~status))
  // Broken rules, and a run that is not complete.
  let broken = Formal.verify(
    ~init=make(),
    ~actions,
    ~step=buggy,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("opened three times", d => d.opens == 3)],
    ~alwaysReach=[("can be opened", d => !d.shut)],
    ~maxDepth=2,
  )
  let label = (a: action) => `${a}!`
  Test.golden("buggy.diagram", Formal.diagram(broken, ~status, ~label))
  Test.golden("buggy.page", Formal.page(broken, ~title="Buggy door", ~status))
}
"#;

#[test]
fn formal_draws_tables_diagrams_and_pages() {
    let tests = format!("{WORLD}{DRAWINGS}");
    let dir = package(
        "formal-drawings",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", DOOR),
            ("src/door.test.hex", &tests),
        ],
    );
    let written = hex_test_with(&dir, &["-update"]);
    assert_eq!(written.stderr, "");
    assert_eq!(written.status, 0, "{}", written.stdout);
    // The drawings are the same each time.
    let again = hex_test(&dir);
    assert_eq!(again.status, 0, "{}", again.stdout);
    let read = |name: &str| {
        std::fs::read_to_string(dir.join("src/testdata").join(format!("{name}.golden"))).unwrap()
    };
    let (table, diagram, page) = (read("door.table"), read("door.diagram"), read("door.page"));
    let (buggy_diagram, buggy_page) = (read("buggy.diagram"), read("buggy.page"));
    let (only_table, only_diagram) = (read("door.only.table"), read("door.only.diagram"));
    let _ = std::fs::remove_dir_all(&dir);
    insta::assert_snapshot!("door_table", table);
    insta::assert_snapshot!("door_diagram", diagram);
    insta::assert_snapshot!("door_page", page);
    insta::assert_snapshot!("buggy_diagram", buggy_diagram);
    insta::assert_snapshot!("buggy_page", buggy_page);
    insta::assert_snapshot!("door_only_table", only_table);
    insta::assert_snapshot!("door_only_diagram", only_diagram);
}

const MODEL_CHECKS: &str = r#"
let verifyDoor = () =>
  Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("the door can be locked", d => d.locked)],
    ~within=fewOpens,
  )

let verifyBuggyDoor = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step=buggy,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("opened three times", d => d.opens == 3)],
    ~maxDepth=2,
  )
  Test.equal(Formal.bounds(report).depth, 2)
  report
}

// The hole a model check closes: a test that never looks at the report
// passes, broken rules and all.
let testBuggyDoorUnchecked = () => {
  let _ = Formal.verify(
    ~init=make(),
    ~actions,
    ~step=buggy,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~maxDepth=2,
  )
}

// A `verify...` name outside a test file is an ordinary function.
let testOrdinaryName = () => Test.equal(verifyNothing(), 1)
"#;

#[test]
fn formal_verify_functions_are_model_checks() {
    // FV7, D267 (c): a function named `verify...` returns its report, and
    // `hex test` runs it as a test that also fails when the report has a
    // problem. Its bounds line is printed when it passes too (D267 (p)).
    let tests = format!("{WORLD}{MODEL_CHECKS}");
    let door = format!("{DOOR}\npub let verifyNothing = (): int => 1\n");
    let dir = package(
        "formal-checks",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", &door),
            ("src/door.test.hex", &tests),
        ],
    );
    // `-run` picks a model check by name, as it picks a test.
    let passing = hex_test_with(&dir, &["-run", "verifyDoor"]);
    assert_eq!(passing.stderr, "");
    assert_eq!(passing.status, 0, "{}", passing.stdout);
    assert_eq!(
        passing.stdout,
        "Formal.verify checked every reachable state within ~within, 9 states and 48 \
         steps, at most 5 deep: 2 rules hold, 1 witness reached\n  \
         warning: step rejected Kick in every state; the world may be too small, or a \
         guard wrong\n\
         ok    formal-checks  1 test  <t>\n",
    );
    let failing = hex_test_with(&dir, &["-run", "verifyBuggyDoor"]);
    assert_eq!(failing.stderr, "");
    assert_eq!(failing.status, 1, "{}", failing.stdout);
    insta::assert_snapshot!(failing.stdout);
    // The same broken model in a test that does not check its report.
    let unchecked = hex_test_with(&dir, &["-run", "testBuggyDoorUnchecked"]);
    assert_eq!(unchecked.status, 0, "{}", unchecked.stdout);
    assert!(
        unchecked.stdout.contains("2 of 2 rules broken"),
        "{}",
        unchecked.stdout
    );
    let ordinary = hex_test_with(&dir, &["-run", "testOrdinaryName", "-v"]);
    assert_eq!(ordinary.status, 0, "{}", ordinary.stdout);
    assert!(
        ordinary.stdout.contains("--- PASS: testOrdinaryName"),
        "{}",
        ordinary.stdout
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_wildcard_holds_step_to_naming_each_constructor() {
    // FV10, D267 (v): `hex test` stops at a `_` over a `@noWildcard` type
    // in the model, once, with the constructors it swallows; the test file
    // may write `| _ =>`. Named, the model builds and runs, its derives
    // included.
    let door = |last: &str| {
        format!(
            "@deriving(Json)\n@noWildcard\npub type state = Open | Closed | Locked\n\n\
             @noWildcard\npub type action = Push | Pull | Lock\n\n\
             pub let step = (s: state, a: action): result<state, string> =>\n  \
             switch (s, a) {{\n  | (Closed, Push) => Ok(Open)\n  | (Open, Pull) => Ok(Closed)\n  \
             | (Closed, Lock) => Ok(Locked)\n  {last} => Error(\"no\")\n  }}\n"
        )
    };
    let tests = "let isOpen = (s: state) =>\n  switch s {\n  | Open => true\n  | _ => false\n  }\n\n\
                 let testStep = () => {\n  Test.equal(step(Closed, Push)->Result.map(isOpen), Ok(true))\n  \
                 Test.equal(Json.print(stateToJson(Locked)), \"\\\"Locked\\\"\")\n}\n";
    let wild = door("| _");
    let dir = package(
        "formal-no-wildcard",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", &wild),
            ("src/door.test.hex", tests),
        ],
    );
    let failing = hex_test(&dir);
    assert_eq!(failing.status, 1, "{}", failing.stdout);
    let output = format!("{}{}", failing.stdout, failing.stderr);
    assert_eq!(output.matches("error:").count(), 1, "{output}");
    assert!(
        output.contains(
            "error: this `_` covers `(state, action)`, and `state` and `action` in it are \
             marked `@noWildcard`"
        ),
        "{output}"
    );
    assert!(output.contains("src/door.hex:13:5"), "{output}");
    assert!(
        output.contains(
            "this swallows `Open`, `Closed` and `Locked` of `state`, and `Push`, `Pull` and \
             `Lock` of `action`"
        ),
        "{output}"
    );
    let named = door("| (Open, Push | Lock)\n  | (Closed, Pull)\n  | (Locked, Push | Pull | Lock)");
    std::fs::write(dir.join("src/door.hex"), named).unwrap();
    let passing = hex_test(&dir);
    assert_eq!(passing.stderr, "");
    assert_eq!(passing.status, 0, "{}", passing.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Copies the package `from` to `to`, without its `target` cache.
fn copy_package(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "target" {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            copy_package(&path, &to.join(&name));
        } else {
            std::fs::copy(&path, to.join(&name)).unwrap();
        }
    }
}

#[test]
fn formal_examples_pass_with_both_backends() {
    // FV6: the two examples of `examples/formal/`, each a model split into
    // modules with one root reducer, pass `hex test` as they are written,
    // golden spec pages included, with Cranelift and with LLVM. The two
    // packages run at the same time.
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/formal");
    let runs: Vec<_> = [("order", 8), ("jsonstore", 11)]
        .into_iter()
        .map(|(name, tests)| {
            let source = examples.join(name);
            std::thread::spawn(move || {
                let dir = std::env::temp_dir()
                    .join(format!("hex-formal-{}-example-{name}", std::process::id()));
                let _ = std::fs::remove_dir_all(&dir);
                copy_package(&source, &dir);
                let mut builds: Vec<&[&str]> = vec![&[]];
                if cfg!(feature = "llvm") {
                    builds.push(&["-release"]);
                }
                for args in builds {
                    let run = hex_test_with(&dir, args);
                    assert_eq!(run.stderr, "", "{name} {args:?}");
                    assert_eq!(run.status, 0, "{name} {args:?}: {}", run.stdout);
                    let last = format!("ok    {name}  {tests} tests  <t>\n");
                    assert!(
                        run.stdout.ends_with(&last),
                        "{name} {args:?}: {}",
                        run.stdout
                    );
                    assert!(
                        !run.stdout.contains("Not complete"),
                        "{name} {args:?}: {}",
                        run.stdout
                    );
                }
                let _ = std::fs::remove_dir_all(&dir);
            })
        })
        .collect();
    for run in runs {
        run.join().unwrap();
    }
}
