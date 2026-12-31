//! `Formal` (stdlib §7, D267, FV3–FV5): `Formal.verify` with its four kinds
//! of rules, `problems`, `bounds`, `replay`, `paths`, and the texts of
//! `table`, `diagram` and `page`, run by `hex test` on a small model of a
//! door. One package checks what the reports hold, test by test; another
//! prints them, one test only, so that the text is in one order; a third
//! writes the drawings as golden files; a fourth prints the traces of a
//! shop, with what each step changed (FV14). A test runs `hex test` in
//! the two examples of `examples/formal/` (FV6) with both backends. The
//! last ones run `hex verify` (FV13): the pages and the JSON of a door's
//! model checks, its errors, and the pages of the two examples. The last
//! one follows a system with `Formal.follow` (D267 (af)), and the very last
//! checks who sees the `pub` items of a test file (D267 (ad)).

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
    ~neverAccepted=["Kick"],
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
      runs: None,
      seed: None,
      symmetry: false,
    },
  )
}

let testEachBrokenRuleOnceWithItsShortestTrace = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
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
  Test.equal(problems->Array.unsafeGet(0).state, "{shut: true, locked: true, opens: 0}")
  Test.equal(problems->Array.unsafeGet(1).state, "{shut: false, locked: true, opens: 1}")
}

let testARuleInBothListsReportsItsShorterTrace = () => {
  // The step part breaks first in the search (Open, then Close: 2 steps),
  // the state part in a state met later but nearer (Lock: 1 step).
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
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
    ~neverAccepted=["Kick"],
    ~step,
    ~moves=[("a kick is accepted", kicks)],
    ~within=fewOpens,
  )
  Test.equal(found(report), [("a kick is accepted", Formal.Move, 1, ["Kick(1)"])])
  Test.equal(
    Formal.problems(report)->Array.unsafeGet(0).message,
    "rule \"a kick is accepted\" is broken by step 1, which was rejected with Never:\n    1. Kick(1)   rejected: Never\n    state before it: {shut: true, locked: false, opens: 0}\n    replay: Formal.replay(~init, ~step, ~actions=[Kick(1)])",
  )
}

let testAWitnessNeverReached = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
    ~step,
    ~reach=[("opened three times", d => d.opens == 3), ("open", d => !d.shut)],
    ~within=d => d.opens < 2,
  )
  Test.equal(found(report), [("opened three times", Formal.Reach, 0, [])])
  Test.equal(
    Formal.problems(report)->Array.unsafeGet(0).message,
    "witness \"opened three times\" is never reached: it is false in every reachable state within ~within",
  )
}

let testAStepWitnessNeverReached = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
    ~step,
    ~reachMove=[
      ("a kick is accepted", (_, a, r) => a == Kick(1) && Result.isOk(r)),
      ("a locked door unlocks", (d, a, r) => d.locked && a == Unlock && Result.isOk(r)),
    ],
    ~maxDepth=3,
  )
  Test.equal(found(report), [("a kick is accepted", Formal.ReachMove, 0, [])])
  Test.equal(
    Formal.problems(report)->Array.unsafeGet(0).message,
    "witness \"a kick is accepted\" never happens: it is false for every step from every state up to 3 steps",
  )
}

let testAnActionNeverAcceptedIsAProblem = () => {
  let report = Formal.verify(~init=make(), ~actions, ~step, ~maxDepth=1)
  Test.equal(
    found(report),
    [
      ("Close", Formal.NeverAccepted, 0, []),
      ("Unlock", Formal.NeverAccepted, 0, []),
      ("Kick", Formal.NeverAccepted, 0, []),
    ],
  )
  Test.equal(
    Formal.problems(report)->Array.unsafeGet(2).message,
    "action Kick is never accepted: step rejected it in every state up to 1 step. List it in ~neverAccepted if no state should accept it; otherwise the world may be too small, or a guard wrong",
  )
  Test.equal(Formal.bounds(report).neverAccepted, ["Close", "Unlock", "Kick"])
  // A constructor listed may still be accepted, by a planted bug say.
  let listed = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~neverAccepted=["Open", "Close", "Unlock", "Kick"],
    ~maxDepth=1,
  )
  Test.equal(Formal.problems(listed), [])
}

let buggyRun = (expect: array<(string, int)>) =>
  Formal.verify(
    ~init=make(),
    ~actions,
    ~step=buggy,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("opened three times", d => d.opens == 3)],
    ~maxDepth=2,
    ~expect,
  )

let testExpectedProblemsAreNoProblems = () => {
  // Kick is never accepted, but a run given `~expect` does not say so.
  let report = buggyRun(
    [
      ("only an unlocked door opens", 2),
      ("a locked door is shut", 2),
      ("opened three times", 0),
    ],
  )
  Test.equal(Formal.problems(report), [])
  // An empty `~expect` expects nothing, so Kick is a problem again.
  Test.equal(
    found(buggyRun([]))->Array.map(((rule, kind, _, _)) => (rule, kind)),
    [
      ("only an unlocked door opens", Formal.Move),
      ("a locked door is shut", Formal.Always),
      ("opened three times", Formal.Reach),
      ("Kick", Formal.NeverAccepted),
    ],
  )
  let page = Formal.page(report)
  Test.equal(
    page->String.includes(": 2 of 2 rules broken, as expected, 1 of 1 witness not reached, as expected\n"),
    true,
  )
  Test.equal(
    page->String.includes("| only an unlocked door opens | broken by step 2, as expected |"),
    true,
  )
  Test.equal(page->String.includes("| opened three times | not reached, as expected |"), true)
  Test.equal(
    page->String.includes("rule \"a locked door is shut\" is broken after 2 steps, as expected:\n"),
    true,
  )
}

let testAnExpectationNotMetIsAProblem = () => {
  let report = buggyRun([("a locked door is shut", 3), ("only an unlocked door opens", 2)])
  Test.equal(
    found(report),
    [("a locked door is shut", Formal.Expected, 2, ["Open", "Lock"]), ("opened three times", Formal.Reach, 0, [])],
  )
  Test.equal(
    Formal.problems(report)->Array.unsafeGet(0).message->String.startsWith(
      "rule \"a locked door is shut\" was expected broken after 3 steps, but rule \"a locked door is shut\" is broken after 2 steps:\n",
    ),
    true,
  )
  let held = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[lockedIsShut],
    ~reach=[("the door can be locked", d => d.locked)],
    ~expect=[("a locked door is shut", 2), ("the door can be locked", 0), ("step", 1)],
    ~within=fewOpens,
  )
  Test.equal(
    Formal.problems(held)->Array.map(p => p.message),
    [
      "rule \"a locked door is shut\" was expected broken after 2 steps, but holds",
      "witness \"the door can be locked\" was expected never reached, but is reached",
      "step was expected to panic after 1 step, but did not",
    ],
  )
}

let testAMisspeltExpectationPanics = () =>
  Test.equal(
    Task.isolate(() => buggyRun([("a locked dor is shut", 2)]))
    ->Result.map(_ => ())
    ->Result.mapError(p => p.message),
    Error(
      "Formal.verify: ~expect names \"a locked dor is shut\", which is no rule or witness of this check, nor \"step\": check its spelling",
    ),
  )

let testASampleOnlyWarns = () => {
  let warned = Formal.sample(~init=make(), ~actions, ~step, ~runs=5, ~steps=3)
  Test.equal(Formal.problems(warned), [])
  Test.equal(
    Formal.page(warned)
    ->String.includes("- step rejected Kick in every state the runs tried"),
    true,
  )
  let listed = Formal.sample(
    ~init=make(),
    ~actions,
    ~step,
    ~neverAccepted=["Kick"],
    ~runs=5,
    ~steps=3,
  )
  Test.equal(Formal.page(listed)->String.includes("Warnings"), false)
}

let testAMisspeltNameNeverAcceptedPanics = () =>
  Test.equal(
    Task.isolate(
      () => Formal.verify(~init=make(), ~actions, ~step, ~neverAccepted=["Kik"]),
    )
    ->Result.map(_ => ())
    ->Result.mapError(p => p.message),
    Error(
      "Formal.verify: ~neverAccepted names Kik, which is no action constructor of ~actions (Open, Close, Lock, Unlock, Kick): check its spelling",
    ),
  )

let testPanicsAreProblemsWithTheirTrace = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Close", "Kick"],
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
    ~neverAccepted=["Kick"],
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
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
    ~step,
    ~maxStates=4,
  )
  Test.equal(found(report), [("~maxStates", Formal.TooManyStates, 0, [])])
  Test.equal(
    Formal.problems(report)->Array.unsafeGet(0).message,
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
    ~neverAccepted=["Kick"],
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
    ~neverAccepted=["Unlock", "Kick"],
    ~step=(d, a) => if d.locked && a == Unlock { Error(Never) } else { step(d, a) },
    ~always=[lockedIsShut],
    ~alwaysReach=[("can be opened", d => !d.shut)],
    ~within=fewOpens,
  )
  Test.equal(found(report), [("can be opened", Formal.AlwaysReach, 1, ["Lock"])])
  Test.equal(
    Formal.problems(report)->Array.unsafeGet(0).message,
    "rule \"can be opened\" is broken after 1 step: from this state no state where it is true can be reached:\n    1. Lock   locked: false → true\n    state: {shut: true, locked: true, opens: 0}\n    replay: Formal.replay(~init, ~step, ~actions=[Lock])",
  )
}

let testAlwaysReachHolds = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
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
    ~neverAccepted=["Kick"],
    ~step,
    ~alwaysReach=[neverOpened],
    ~canon=d => if d.opens > 1 { {...d, opens: 1} } else { d },
  )
  Test.equal(found(all), [("never opened", Formal.AlwaysReach, 1, ["Open"])])
  // A state not expanded may have steps back nobody tried: no alarm.
  let deep = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Close", "Unlock", "Kick"],
    ~step,
    ~alwaysReach=[neverOpened],
    ~maxDepth=1,
  )
  Test.equal(Formal.problems(deep), [])
  let within = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Close", "Kick"],
    ~step,
    ~alwaysReach=[neverOpened],
    ~within=d => d.opens < 1,
  )
  Test.equal(Formal.problems(within), [])
  // A step to a state `~maxStates` left out is one nobody followed.
  let stopped = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Close", "Unlock", "Kick"],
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

let constructorOf = (a: action) => `${a}`->String.split("(")->Array.unsafeGet(0)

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
      let cells = line->String.unsafeSlice(2, String.length(line) - 2)->String.split(" | ")
      for c in 1 to cells->Array.length - 1 {
        for group in cells->Array.unsafeGet(c)->String.split("; ") {
          if group->String.startsWith("to ") {
            for after in group->String.unsafeSlice(3, String.length(group))->String.split(", ") {
              moves->Array.push(`${cells->Array.unsafeGet(0)} ${columns->Array.unsafeGet(c - 1)} ${after}`)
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
        run.stdout.ends_with("ok    formal  21 tests  <t>\n"),
        "{}",
        run.stdout
    );
}

const REPORT: &str = r#"
let testReport = () => {
  let _ = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
    ~step,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("the door can be locked", d => d.locked)],
    ~within=fewOpens,
  )
  let _ = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
    ~step,
    ~always=[lockedIsShut],
    ~maxDepth=2,
  )
  let _ = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
    ~step,
    ~maxStates=4,
  )
  let _ = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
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
    ~neverAccepted=["Kick"],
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
    ~neverAccepted=["Kick"],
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
    ~neverAccepted=["Kick"],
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
         steps, at most 5 deep: 2 rules hold, 1 witness reached\n\
         ok    formal-checks  1 test  <t>\n",
    );
    // With `-v` only the line of the test is added: a kick listed in
    // `~neverAccepted` is no warning (FV33, FV36, D357 (b)).
    let verbose = hex_test_with(&dir, &["-v", "-run", "verifyDoor"]);
    assert!(
        verbose.stdout.contains("--- PASS: verifyDoor") && !verbose.stdout.contains("warning"),
        "{}",
        verbose.stdout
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
                 Test.equal(Json.print(Json.toJson(Locked)), \"\\\"Locked\\\"\")\n}\n";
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

/// A shop whose state has nested records, a variant with payloads, an
/// array, a `Map`, a `Set`, a long string and a hidden field; a counter
/// whose state is a pair; and a gauge with a `Show` of its own (FV14).
const SHOP: &str = r#"pub type shipping = {carrier: string, days: int}

pub type status = Cart | Paid(int, string) | Shipped(shipping)

pub type item = {sku: string, qty: int}

pub type address = {city: string, zip: string}

pub type owner = {name: string, address: address}

@noShow
pub type token = {value: int}

pub type t = {
  status: status,
  items: array<item>,
  stock: Map.t<string, int>,
  tags: Set.t<string>,
  owner: owner,
  note: string,
  token: token,
}

pub type action =
  | Add(string)
  | Remove(string)
  | Pay
  | Ship
  | Rush
  | Tag(string)
  | Move(string)
  | Note
  | Refresh
  | Touch
  | Drop(string)
  | Stock(string)

pub type error = Closed | Empty | Missing(string)

pub let make = (): t => {
  let mut stock = Map.make()
  stock->Map.set("apple", 2)
  stock->Map.set("pear", 1)
  {
    status: Cart,
    items: [],
    stock,
    tags: Set.make(),
    owner: {name: "Ada", address: {city: "Oslo", zip: "0150"}},
    note: "",
    token: {value: 0},
  }
}

let open_ = (s: t): bool =>
  switch s.status {
  | Cart => true
  | _ => false
  }

pub let step = (s: t, a: action): result<t, error> =>
  switch a {
  | Add(_) if !open_(s) => Error(Closed)
  | Add(sku) => {
    let left = s.stock->Map.get(sku)->Option.getOr(0)
    if left == 0 { return Error(Missing(sku)) }
    let mut stock = s.stock
    stock->Map.set(sku, left - 1)
    let mut items = s.items
    switch items->Array.findIndex(i => i.sku == sku) {
    | Some(k) => items[k] = {...items->Array.unsafeGet(k), qty: items->Array.unsafeGet(k).qty + 1}
    | None => items->Array.push({sku, qty: 1})
    }
    Ok({...s, items, stock})
  }
  | Remove(sku) => {
    let items = s.items->Array.filter(i => i.sku != sku)
    if items->Array.length == s.items->Array.length {
      return Error(Missing(sku))
    }
    Ok({...s, items})
  }
  | Pay if !open_(s) => Error(Closed)
  | Pay if s.items->Array.length == 0 => Error(Empty)
  | Pay => Ok({...s, status: Paid(s.items->Array.length * 10, "card")})
  | Ship =>
    switch s.status {
    | Paid(_, _) =>
      Ok(
        {
          ...s,
          status: Shipped({carrier: "a carrier with a long name", days: 3}),
        },
      )
    | _ => Error(Closed)
    }
  | Rush =>
    switch s.status {
    | Shipped(sh) if sh.days > 1 =>
      Ok({...s, status: Shipped({...sh, days: sh.days - 1})})
    | _ => Error(Closed)
    }
  | Tag(t) => {
    let mut tags = s.tags
    tags->Set.add(t)
    Ok({...s, tags})
  }
  | Move(city) =>
    Ok({...s, owner: {...s.owner, address: {...s.owner.address, city}}})
  | Note =>
    Ok(
      {
        ...s,
        note: `${s.note}${"a long note that goes on and on about the order, "}`,
      },
    )
  | Refresh => Ok({...s, token: {value: s.token.value + 1}})
  | Touch => Ok(s)
  | Drop(sku) => {
    let mut stock = s.stock
    if !stock->Map.delete(sku) { return Error(Missing(sku)) }
    Ok({...s, stock})
  }
  | Stock(sku) => {
    let mut stock = s.stock
    stock->Map.set(sku, 5)
    Ok({...s, stock})
  }
  }

// A counter whose state is the pair (count, effects of the last step).
pub type counted = (int, array<string>)

pub type tick = Up | Down | Label(string)

pub let count = (c: counted, a: tick): result<counted, string> => {
  let (n, _) = c
  switch a {
  | Up => Ok((n + 1, [`sent ${n + 1}`]))
  | Down if n == 0 => Error("at zero")
  | Down => Ok((n - 1, []))
  | Label(_) => Ok((n + 1, []))
  }
}

// A gauge with its own `Show`.
pub type gauge = {level: int}

impl Show for gauge = {
  let show = g => `level ${g.level} of 5`
}

pub type meter = {name: string, gauge: gauge}

pub let fill = (m: meter, a: tick): result<meter, string> =>
  switch a {
  | Up => Ok({...m, gauge: {level: m.gauge.level + 1}})
  | _ => Error("no")
  }
"#;

/// One problem per kind of change, printed by `verify`.
const TRACES: &str = r#"let testTraces = () => {
  // Nested records, an array and a map: two apples, then a pear.
  let _ = Formal.verify(
    ~init=make(),
    ~actions=[Add("apple"), Add("pear"), Remove("apple"), Move("Bergen")],
    ~step,
    ~always=[
      (
        "no two apples and a pear in Bergen",
        s =>
          !(s.owner.address.city == "Bergen"
            && s.items->Array.length == 2
            && s.items->Array.unsafeGet(0).qty == 2),
      ),
    ],
  )
  // An array and a map that lose and gain, and a set that gains.
  let _ = Formal.verify(
    ~init=make(),
    ~actions=[
      Add("pear"),
      Remove("pear"),
      Drop("apple"),
      Stock("fig"),
      Tag("gift"),
    ],
    ~step,
    ~always=[
      (
        "figs come with a gift",
        s =>
          !(s.stock->Map.has("fig")
            && s.tags->Set.size == 1
            && !s.stock->Map.has("apple")
            && s.stock->Map.get("pear") == Some(0)
            && s.items == []),
      ),
    ],
    ~maxDepth=5,
  )
  // A variant changing constructor and payload; a step rejected.
  let _ = Formal.verify(
    ~init=make(),
    ~actions=[Add("pear"), Pay, Ship, Rush],
    ~step,
    ~always=[("not rushed twice", s =>
      switch s.status {
      | Shipped(sh) => sh.days > 1
      | _ => true
      })],
    ~moves=[("rush is accepted", (_, a, r) => a != Rush || Result.isOk(r))],
  )
  // A long string, a step that changes nothing, a hidden change.
  let _ = Formal.verify(
    ~init=make(),
    ~actions=[Note, Refresh, Touch],
    ~step,
    ~moves=[
      (
        "touch changes something",
        (s, a, r) => a != Touch || s.token.value == 0 || r != Ok(s),
      ),
    ],
    ~always=[("short notes", s => String.length(s.note) < 100)],
    ~maxDepth=3,
  )
  // A pair as the state: (count, effects of the last step).
  let _ = Formal.verify(
    ~init=(0, []),
    ~actions=[Up, Down],
    ~step=count,
    ~always=[("below 3", ((n, _)) => n < 3)],
    ~within=((n, _)) => n < 4,
  )
  // Ten steps, each an action too long to keep its changes beside it.
  let _ = Formal.verify(
    ~init=(0, []),
    ~actions=[Label("a label too long to keep the changes beside it")],
    ~step=count,
    ~always=[("below 10", ((n, _)) => n < 10)],
    ~maxDepth=10,
  )
  // A state with a hand-written `Show` inside it.
  let _ = Formal.verify(
    ~init={name: "m", gauge: {level: 0}},
    ~actions=[Up],
    ~step=fill,
    ~always=[("below 2", m => m.gauge.level < 2)],
    ~within=m => m.gauge.level < 3,
  )
  let _ = Formal.verify(
    ~init={level: 0},
    ~actions=[Up],
    ~step=(g, _) => Ok({level: g.level + 1}),
    ~always=[("below 1", g => g.level < 1)],
    ~maxDepth=2,
  )
}
"#;

#[test]
fn formal_traces_show_what_each_step_changed() {
    // FV14 (a), (b): each step of a printed trace says what it changed,
    // read from what `Show` writes, and the trace ends with the call of
    // `Formal.replay` that runs it again.
    let dir = package(
        "formal-traces",
        &[
            ("src/main.hex", MAIN),
            ("src/shop.hex", SHOP),
            ("src/shop.test.hex", TRACES),
        ],
    );
    // The traces are printed by tests that pass: `-v` shows them (FV33).
    let run = hex_test_with(&dir, &["-v"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
    insta::assert_snapshot!(run.stdout);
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
    // FV6: the examples of `examples/formal/` (`order` and `jsonstore`, each
    // a model split into modules with one root reducer, and `todo`, the
    // architecture around an app) pass `hex test` as they are written,
    // golden spec pages included, with Cranelift and with LLVM. The
    // packages run at the same time.
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/formal");
    let packages = [
        ("order", "15 tests"),
        ("jsonstore", "11 tests"),
        ("todo", "5 tests (10 subtests)"),
    ];
    let runs: Vec<_> = packages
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
                    let last = format!("ok    {name}  {tests}  <t>\n");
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

/// Two model checks of the door, one with its actions by hand and one with
/// `Formal.values`, and a test that the two lists are the same.
const BY_TYPE: &str = r#"
let byHand = [Open, Close, Lock, Unlock, Kick(1), Kick(2)]

let byType: array<action> = Formal.values(~ints=[1, 2])

let testTheSameActions = () => Test.equal(byType, byHand)

let verifyByHand = () =>
  Formal.verify(
    ~init=make(),
    ~actions=byHand,
    ~neverAccepted=["Kick"],
    ~step,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~within=fewOpens,
  )

let verifyByType = () =>
  Formal.verify(
    ~init=make(),
    ~actions=byType,
    ~neverAccepted=["Kick"],
    ~step,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~within=fewOpens,
  )
"#;

#[test]
fn formal_values_gives_the_world_the_list_by_hand_gives() {
    // FV8, D267 (ah): `~actions` written with `Formal.values` of a type
    // that asks for `@deriving(Values)` holds the actions of the list by
    // hand, in its order, so `verify` prints the same summary.
    let door = DOOR.replace("pub type action =", "@deriving(Values)\npub type action =");
    let tests = format!("{WORLD}{BY_TYPE}");
    let dir = package(
        "formal-values",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", &door),
            ("src/door.test.hex", &tests),
        ],
    );
    let same = hex_test_with(&dir, &["-run", "testTheSameActions"]);
    assert_eq!(same.stderr, "");
    assert_eq!(same.status, 0, "{}", same.stdout);
    let by_hand = hex_test_with(&dir, &["-run", "verifyByHand"]);
    let by_type = hex_test_with(&dir, &["-run", "verifyByType"]);
    assert_eq!(by_hand.status, 0, "{}", by_hand.stdout);
    assert_eq!(by_type.stderr, "");
    assert_eq!(by_type.stdout, by_hand.stdout);
    assert!(
        by_type
            .stdout
            .starts_with("Formal.verify checked every reachable state within ~within"),
        "{}",
        by_type.stdout
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `hex verify` with `args` in the package `dir`: what it wrote on each
/// stream, as they are.
fn hex_verify(dir: &Path, args: &[&str]) -> Run {
    runtime();
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .arg("verify")
        .args(args)
        .current_dir(dir)
        .env("HEX_LEAK_CHECK", "1")
        .output()
        .unwrap();
    Run {
        status: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// How many lines of `text` start with `prefix`.
fn lines_starting(text: &str, prefix: &str) -> usize {
    text.lines().filter(|line| line.starts_with(prefix)).count()
}

/// The model checks of the door that `hex verify` writes: one with a
/// title and a status, one with neither, and tests that it does not run.
/// The tests check what `page`, `table` and the others take from the
/// report (D267 (w)).
const VERIFY_DOOR: &str = r###"
let verifyDoor = () =>
  Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
    ~step,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~reach=[("the door can be locked", d => d.locked)],
    ~alwaysReach=[("can be opened", d => !d.shut)],
    ~within=fewOpens,
    ~title="Door",
    ~status,
  )

let verifyDoorWithoutAStatus = () =>
  Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Kick"],
    ~step,
    ~always=[lockedIsShut],
    ~maxDepth=2,
  )

let testNotUnderVerify = () => Console.log("a test ran")

let testThePageTakesTheReportsTitleAndStatus = () => {
  let report = verifyDoor()
  Test.equal(Formal.page(report), Formal.page(report, ~title="Door", ~status))
  Test.equal(Formal.table(report), Formal.table(report, ~status))
  Test.equal(Formal.diagram(report), Formal.diagram(report, ~status))
  Test.equal(Formal.paths(report), Formal.paths(report, ~status))
  // What is given wins.
  let shut = (d: t) => if d.locked { "Locked" } else { "Unlocked" }
  Test.equal(
    Formal.page(report, ~title="Lock", ~status=shut)->String.startsWith("# Lock\n"),
    true,
  )
  Test.equal(Formal.table(report, ~status=shut)->String.includes("Locked"), true)
}

let testWithoutAStatusThereIsNoTable = () => {
  let report = verifyDoorWithoutAStatus()
  let page = Formal.page(report)
  Test.equal(page->String.startsWith("# Formal model\n"), true)
  Test.equal(page->String.includes("## Table"), false)
  Test.equal(page->String.includes("## Diagram"), false)
  Test.equal(page->String.includes("## Rules"), true)
  let message = "Formal.table needs the status of a state to draw by: pass ~status to Formal.verify, or to Formal.table"
  Test.equal(
    Task.isolate(() => Formal.table(report))->Result.mapError(p => p.message),
    Error(message),
  )
  let drawn = Task.isolate(() => Formal.diagram(report))
  Test.equal(Result.isError(drawn), true)
  Test.equal(Result.isError(Task.isolate(() => Formal.paths(report))), true)
}
"###;

/// A broken model and a model check that fails a check of its own.
const VERIFY_LOCK: &str = r#"
let actions = [Door.Open, Door.Close, Door.Lock, Door.Unlock]

let verifyBuggyLock = () =>
  Formal.verify(
    ~init=Door.make(),
    ~actions,
    ~step=Door.buggy,
    ~always=[("a locked door is shut", (d: Door.t) => !d.locked || d.shut)],
    ~within=(d: Door.t) => d.opens < 2,
    ~title="Buggy lock",
    ~status=(d: Door.t) => if d.locked { "Locked" } else { "Unlocked" },
  )

let verifyChecksItsReport = () => {
  let report = Formal.verify(~init=Door.make(), ~actions, ~step=Door.step, ~maxDepth=1)
  Console.log("checking the depth")
  Test.equal(Formal.bounds(report).depth, 3)
  report
}
"#;

#[test]
fn hex_verify_writes_the_page_of_each_model_check() {
    // FV13, D267 (o), (w): `hex verify` runs the `verify...` functions and
    // nothing else, and writes the page of each to standard output, in
    // order; what `Formal.verify` printed is on the page, not around it.
    let tests = format!("{WORLD}{VERIFY_DOOR}");
    let dir = package(
        "formal-verify",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", DOOR),
            ("src/door.test.hex", &tests),
            ("src/lock.hex", "pub let size = 1\n"),
            ("src/lock.test.hex", VERIFY_LOCK),
        ],
    );
    // `hex test` runs them all as before: the two door model checks pass,
    // the lock's fail. `-v` shows what the tests that pass printed.
    let tested = hex_test_with(&dir, &["-v"]);
    assert_eq!(tested.status, 1, "{}", tested.stdout);
    assert!(tested.stdout.contains("a test ran"), "{}", tested.stdout);
    assert!(
        tested.stdout.contains("--- FAIL: verifyBuggyLock\n"),
        "{}",
        tested.stdout
    );
    assert!(
        tested.stdout.contains("--- FAIL: verifyChecksItsReport\n"),
        "{}",
        tested.stdout
    );
    assert!(
        tested
            .stdout
            .ends_with("FAIL  formal-verify  2 of 7 tests failed  <t>\n"),
        "{}",
        tested.stdout
    );
    // The door: a page with its table and diagram, and one with neither.
    let door = hex_verify(&dir, &["Door"]);
    assert_eq!(door.status, 0, "{}", door.stderr);
    assert_eq!(
        door.stderr,
        "ok    formal-verify  2 model checks, no problems\n"
    );
    assert!(!door.stdout.contains("a test ran"), "{}", door.stdout);
    // The line `verify` prints is in each page, under its title, once.
    assert_eq!(lines_starting(&door.stdout, "# "), 2, "{}", door.stdout);
    assert_eq!(
        lines_starting(&door.stdout, "Formal.verify checked"),
        2,
        "{}",
        door.stdout
    );
    assert!(door.stdout.starts_with("# Door\n\nFormal.verify checked"));
    insta::assert_snapshot!("verify_door", door.stdout);
    // Every model check: the lock's has problems, and one fails a check of
    // its own, which standard error reports with what it printed.
    let all = hex_verify(&dir, &[]);
    assert_eq!(all.status, 1, "{}", all.stderr);
    assert!(all.stdout.starts_with(&door.stdout), "{}", all.stdout);
    assert_eq!(lines_starting(&all.stdout, "# "), 3, "{}", all.stdout);
    let lock = &all.stdout[door.stdout.len()..];
    insta::assert_snapshot!("verify_buggy_lock", lock);
    insta::assert_snapshot!("verify_stderr", all.stderr);
    // A module whose test file has no model checks, or no test file.
    let unknown = hex_verify(&dir, &["Dor", "Lock"]);
    assert_eq!(unknown.status, 2, "{}", unknown.stderr);
    assert_eq!(unknown.stdout, "");
    insta::assert_snapshot!("verify_unknown_module", unknown.stderr);
    // The same as JSON: one document.
    let json = hex_verify(&dir, &["--json"]);
    assert_eq!(json.status, 1, "{}", json.stderr);
    assert_eq!(json.stderr, all.stderr);
    assert_eq!(json.stdout.lines().count(), 1, "{}", json.stdout);
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    insta::assert_snapshot!("verify_json", serde_json::to_string_pretty(&value).unwrap());
    // The same each time.
    assert_eq!(hex_verify(&dir, &["--json"]).stdout, json.stdout);
    // Built with LLVM, the same document.
    if cfg!(feature = "llvm") {
        let release = hex_verify(&dir, &["--release"]);
        assert_eq!(release.status, 1, "{}", release.stderr);
        assert_eq!(release.stdout, all.stdout);
        assert_eq!(release.stderr, all.stderr);
        // FV34: the second build takes its units from the release cache.
        let again = Command::new(env!("CARGO_BIN_EXE_hex"))
            .args(["verify", "--release"])
            .current_dir(&dir)
            .env("HEX_BUILD_STATS", "1")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&again.stderr);
        assert!(
            stderr.starts_with("hex: formal-verify-verify: 0 units compiled\n"),
            "{stderr}"
        );
        assert_eq!(String::from_utf8_lossy(&again.stdout), all.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_with_no_model_checks_says_so() {
    let dir = package(
        "formal-none",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", DOOR),
            (
                "src/door.test.hex",
                "let testOpens = () => Test.equal(Result.isOk(step(make(), Open)), true)\n",
            ),
        ],
    );
    let none = hex_verify(&dir, &[]);
    assert_eq!(none.status, 0, "{}", none.stderr);
    assert_eq!(none.stdout, "");
    assert_eq!(
        none.stderr,
        "hex verify: no model checks in formal-none: no test file has a function named \
         `verify...`\n"
    );
    let json = hex_verify(&dir, &["--json"]);
    assert_eq!(json.status, 0, "{}", json.stderr);
    assert_eq!(
        json.stdout,
        "{\"version\":1,\"package\":\"formal-none\",\"checks\":[]}\n"
    );
    let named = hex_verify(&dir, &["Door"]);
    assert_eq!(named.status, 2, "{}", named.stderr);
    assert_eq!(
        named.stderr,
        "hex verify: no model checks in module `Door`\n  = help: no test file of this \
         package has a function named `verify...`\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_on_the_examples() {
    // FV13: the spec pages of the two examples of `examples/formal/`. The
    // smaller models are kept whole; of the larger, the titles and the
    // status. The two packages run at the same time.
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/formal");
    let runs: Vec<_> = [
        (
            "order",
            vec!["Order", "Session"],
            "domain/testdata/Order.spec.golden",
            vec![
                "# App: verifyRulesHoldInEveryReachableApp",
                "# Order",
                "# Session",
            ],
        ),
        (
            "jsonstore",
            vec!["Billing", "Session"],
            "testdata/Billing.spec.golden",
            vec![
                "# ApiKey: verifyRulesHoldForEveryKey",
                "# App: verifyRulesHoldAcrossModules",
                "# Billing, as user 1 sees it",
                "# Session",
                "# Trail: verifyRulesHold",
            ],
        ),
    ]
    .into_iter()
    .map(|(name, small, golden, titles)| {
        let source = examples.join(name);
        std::thread::spawn(move || {
            let dir = std::env::temp_dir()
                .join(format!("hex-formal-{}-verify-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            copy_package(&source, &dir);
            let mut builds: Vec<&[&str]> = vec![&[]];
            if cfg!(feature = "llvm") {
                builds.push(&["--release"]);
            }
            let mut pages = None;
            for args in builds {
                let run = hex_verify(&dir, args);
                assert_eq!(run.status, 0, "{name} {args:?}: {}", run.stderr);
                let line = format!("ok    {name}  {} model checks, no problems\n", titles.len());
                assert_eq!(run.stderr, line, "{name} {args:?}");
                let found: Vec<&str> = (run.stdout.lines())
                    .filter(|line| line.starts_with("# "))
                    .collect();
                assert_eq!(found, titles, "{name} {args:?}");
                assert!(!run.stdout.contains("Not complete"), "{name} {args:?}");
                assert_eq!(pages.get_or_insert(run.stdout.clone()), &run.stdout);
            }
            let run = hex_verify(&dir, &small);
            assert_eq!(run.status, 0, "{name}: {}", run.stderr);
            // The first page is the one its test keeps as a golden file,
            // where `Order` adds a table per actor below it.
            let golden = std::fs::read_to_string(dir.join("src").join(golden)).unwrap();
            let first = run.stdout.split("\n\n# ").next().unwrap();
            assert!(golden.starts_with(first), "{name}: {first}");
            let _ = std::fs::remove_dir_all(&dir);
            (name, run.stdout)
        })
    })
    .collect();
    for run in runs {
        let (name, stdout) = run.join().unwrap();
        insta::assert_snapshot!(format!("verify_example_{name}"), stdout);
    }
}

/// A player that `hex verify --play --port 0` started in a package: killed
/// when dropped, so that a failed assertion does not leave it running.
struct Player {
    child: std::process::Child,
    port: u16,
    /// What it printed on standard error before it listened.
    printed: String,
}

impl Drop for Player {
    fn drop(&mut self) {
        // The server is a child of `hex verify`: the whole process group
        // goes, as with Ctrl-C. Not with the program `kill`: Debian's reads
        // only the first digit of `-1234`, and `-1` is every process.
        // SAFETY: a signal to the group that `play` made, whose leader is
        // not waited for yet.
        unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) };
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts the player of the package `dir` with `args`, and waits for the
/// line that gives its address.
fn play(dir: &Path, args: &[&str]) -> Player {
    use std::io::BufRead;
    use std::os::unix::process::CommandExt;
    runtime();
    let mut child = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(["verify", "--play", "--port", "0"])
        .args(args)
        .current_dir(dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let mut player = Player {
        child,
        port: 0,
        printed: String::new(),
    };
    for line in std::io::BufReader::new(stderr).lines() {
        let line = line.unwrap();
        player.printed.push_str(&line);
        player.printed.push('\n');
        if let Some(rest) = line.split_once("on http://127.0.0.1:").map(|(_, r)| r) {
            let port = rest.split(' ').next().unwrap();
            player.port = port.parse().unwrap();
            return player;
        }
    }
    panic!("the player stopped before it listened:\n{}", player.printed);
}

/// The status and the body of `GET path` from the player, over a plain
/// TCP connection.
fn get(player: &Player, path: &str) -> (u16, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", player.port)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    let answer = String::from_utf8(answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    let chunked = head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked");
    if !chunked {
        return (status, body.to_string());
    }
    let mut out = String::new();
    let mut rest = body;
    while let Some((size, after)) = rest.split_once("\r\n") {
        let size = usize::from_str_radix(size.trim(), 16).unwrap();
        if size == 0 {
            break;
        }
        out.push_str(&after[..size]);
        rest = &after[size + 2..];
    }
    (status, out)
}

/// The section with id `id` of a page.
fn section<'a>(html: &'a str, id: &str) -> &'a str {
    let start = html
        .find(&format!(r#"<section id="{id}">"#))
        .unwrap_or_else(|| panic!("no section {id}: {html}"));
    let end = html[start..].find("</section>").unwrap() + start;
    &html[start..end]
}

/// A page with its stylesheet and the script that keeps the reader's place
/// left out, for a snapshot.
fn without_style(html: &str) -> String {
    let html = match (html.find("<style>"), html.find("</style>")) {
        (Some(start), Some(end)) => format!("{}<style>…{}", &html[..start], &html[end..]),
        _ => html.to_string(),
    };
    match html.find("<script>") {
        Some(start) => {
            let end = html[start..].find("</script>").unwrap() + start;
            format!("{}<script>…{}", &html[..start], &html[end..])
        }
        None => html,
    }
}

/// A model whose states and actions print what HTML would read as tags.
const VERIFY_TAGS: &str = r#"
let verifyTags = () =>
  Formal.verify(
    ~init="<b>",
    ~actions=["<i>&"],
    ~step=(s: string, a: string) => if String.length(s) < 9 { Ok(`${s}${a}`) } else { Error("</p>") },
  )
"#;

/// A step problem: a rule of `~moves` broken by a step `step` rejects;
/// and a status per number of opens, so that playing on past `~within`
/// reaches a status the table has no row for.
const VERIFY_KICKS: &str = r#"
let verifyKicks = () =>
  Formal.verify(
    ~init=Door.make(),
    ~actions=[Door.Open, Door.Close, Door.Kick(1)],
    ~neverAccepted=["Kick"],
    ~step=Door.step,
    ~moves=[
      (
        "a kick is accepted",
        (_: Door.t, a: Door.action, r: result<Door.t, Door.error>) =>
          switch a {
          | Door.Kick(_) => Result.isOk(r)
          | _ => true
          },
      ),
    ],
    ~within=(d: Door.t) => d.opens < 2,
    ~title="Kicks",
    ~status=(d: Door.t) => `Opens${d.opens}`,
  )

// `~canon` stores every door shut, so the search opens it twice in a row:
// the trace it reports does not replay through `step`.
let verifyForgetful = () =>
  Formal.verify(
    ~init=Door.make(),
    ~actions=[Door.Open],
    ~step=Door.step,
    ~always=[("opened at most once", (d: Door.t) => d.opens < 2)],
    ~canon=(d: Door.t) => {...d, shut: true},
    ~within=(d: Door.t) => d.opens < 3,
  )
"#;

/// The text of a page without its stylesheet, a line for each block.
fn page_text(html: &str) -> String {
    let body = html.split("</head>").nth(1).unwrap_or(html);
    let mut out = String::new();
    let mut tag = false;
    for c in body.chars() {
        match c {
            '<' => tag = true,
            '>' => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The buggy door as one line of a bug matrix: the problems it should
/// find, given to `~expect`.
const VERIFY_EXPECTED: &str = r#"
let verifyBuggyDoorAsExpected = () =>
  Formal.verify(
    ~init=make(),
    ~actions,
    ~step=buggy,
    ~always=[lockedIsShut],
    ~moves=[opensUnlocked],
    ~maxDepth=2,
    ~expect=[("only an unlocked door opens", 2), ("a locked door is shut", 2)],
    ~title="Buggy door",
    ~status,
  )
"#;

#[test]
fn hex_verify_shows_what_was_expected() {
    // FV35, D357 (a), D359 (C): a model check whose problems are all
    // expected passes, and every reader says "as expected".
    let tests = format!("{WORLD}{VERIFY_EXPECTED}");
    let dir = package(
        "formal-expected",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", DOOR),
            ("src/door.test.hex", &tests),
        ],
    );
    let tested = hex_test(&dir);
    assert_eq!(tested.status, 0, "{}", tested.stdout);
    assert_eq!(
        tested.stdout,
        "Formal.verify checked every state up to 2 steps, 5 states and 18 steps: \
         2 of 2 rules broken, as expected, no witnesses\n\
         ok    formal-expected  1 test  <t>\n",
    );
    let verbose = hex_test_with(&dir, &["-v"]);
    assert!(
        verbose
            .stdout
            .contains("\nrule \"a locked door is shut\" is broken after 2 steps, as expected:\n"),
        "{}",
        verbose.stdout
    );
    let page = hex_verify(&dir, &[]);
    assert_eq!(page.status, 0, "{}", page.stderr);
    assert_eq!(
        page.stderr,
        "ok    formal-expected  1 model check, no problems\n"
    );
    for want in [
        "| a locked door is shut | broken after 2 steps, as expected |",
        "\n## Expected problems\n",
    ] {
        assert!(page.stdout.contains(want), "{want}\n{}", page.stdout);
    }
    assert!(!page.stdout.contains("## Problems"), "{}", page.stdout);
    let json = hex_verify(&dir, &["--json"]);
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let check = &value["checks"][0];
    assert_eq!(check["holds"], true);
    assert_eq!(check["problems"].as_array().unwrap().len(), 0);
    assert_eq!(check["expected"].as_array().unwrap().len(), 2);
    assert_eq!(
        check["rules"][0]["result"],
        "broken after 2 steps, as expected"
    );
    // The player shows the expected problems, not as problems.
    let player = play(&dir, &[]);
    let (_, problems) = get(&player, "/verifyBuggyDoorAsExpected?tab=problems");
    assert!(!problems.contains(r#"class="badge""#), "{problems}");
    assert!(
        problems.contains(
            r#"<p class="ok">rule "a locked door is shut" is broken after 2 steps, as expected</p>"#
        ),
        "{problems}"
    );
    drop(player);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_html_writes_the_page_and_the_explored_graph() {
    // FV28, D267 (r): one file per model check, the spec page as HTML,
    // and links that stay inside the graph the run stored.
    let tests = format!("{WORLD}{VERIFY_DOOR}");
    let dir = package(
        "formal-html",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", DOOR),
            ("src/door.test.hex", &tests),
        ],
    );
    let run = hex_verify(&dir, &["--html", "site"]);
    assert_eq!(run.status, 0, "{}\n{}", run.stdout, run.stderr);
    assert!(
        run.stderr
            .contains("hex verify: wrote 2 model checks to site"),
        "{}",
        run.stderr
    );
    let index = std::fs::read_to_string(dir.join("site/index.html")).unwrap();
    assert!(index.contains("href=\"verifyDoor.html\""), "{index}");
    assert!(
        index.contains("href=\"verifyDoorWithoutAStatus.html\""),
        "{index}"
    );
    assert!(index.contains("no problems"), "{index}");
    let page = std::fs::read_to_string(dir.join("site/verifyDoor.html")).unwrap();
    assert!(page.starts_with("<!DOCTYPE html>"), "{page}");
    for want in [
        ">Door<",
        "a locked door is shut",
        "holds",
        "stateDiagram-v2",
        "id=\"s-0\"",
        "id=\"explored\"",
        "rejected:",
        "cdn.jsdelivr.net",
        "does not call step",
    ] {
        assert!(page.contains(want), "{want} missing:\n{page}");
    }
    assert!(!page.contains("---"), "{page}");
    let mut linked = false;
    let mut rest = page.as_str();
    while let Some(at) = rest.find("href=\"#s-") {
        let tail = &rest[at + "href=\"#s-".len()..];
        let id: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
        assert!(!id.is_empty(), "{page}");
        assert!(
            page.contains(&format!("id=\"s-{id}\"")),
            "link to missing state {id}"
        );
        linked = true;
        rest = &tail[id.len()..];
    }
    assert!(linked, "{page}");
    let bounded = std::fs::read_to_string(dir.join("site/verifyDoorWithoutAStatus.html")).unwrap();
    assert!(bounded.contains("Not complete"), "{bounded}");
    assert!(bounded.contains("id=\"s-0\""), "{bounded}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_html_writes_tables_of_any_characters() {
    // The cells of a table were read a byte at a time, and one character
    // beyond ASCII in a comment or a rule stopped the page.
    let main = r#"@deriving(Doc)
pub type status =
  /** The order waits: “café” | bar. */
  | Waiting
  /** Paid. */
  | Paid
@deriving(Doc)
pub type action =
  /** Pays → done. */
  | Pay
pub let step = (s: status, a: action): result<status, string> =>
  switch (s, a) {
  | (Waiting, Pay) => Ok(Paid)
  | (Paid, Pay) => Error("already paid – é")
  }
pub let main = (_args: array<string>): result<unit, Error.t> => Ok()
"#;
    let tests = r#"let verifyRules = () =>
  Formal.verify(
    ~init=Main.Waiting,
    ~actions=[Main.Pay],
    ~step=Main.step,
    ~always=[("paid – é", _ => true)],
    ~status=s => `${s}`,
    ~statusDoc=Doc.of,
    ~actionDoc=Doc.of,
  )
"#;
    let dir = package(
        "formal-html-text",
        &[("src/main.hex", main), ("src/main.test.hex", tests)],
    );
    let run = hex_verify(&dir, &["--html", "site"]);
    assert_eq!(run.status, 0, "{}\n{}", run.stdout, run.stderr);
    let page = std::fs::read_to_string(dir.join("site/verifyRules.html")).unwrap();
    for want in [
        "The order waits: “café” | bar.",
        "Pays → done.",
        "paid – é",
        "already paid – é",
    ] {
        assert!(page.contains(want), "no `{want}` in {page}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_of_a_file_named_beyond_ascii() {
    // The first byte of the name was cut from the rest to be raised: that
    // stopped the page. And an error of two lines broke the row of its table.
    let tests = r#"let verifyCounter = () =>
  Formal.verify(
    ~init=0,
    ~actions=[1],
    ~step=(s: int, a) => if s + a > 1 { Error("too many:\nat most 1") } else { Ok(s + a) },
    ~status=s => `S${s}`,
  )
"#;
    let dir = package(
        "formal-name",
        &[("src/main.hex", MAIN), ("src/église.test.hex", tests)],
    );
    let run = hex_verify(&dir, &[]);
    assert_eq!(run.status, 0, "{}\n{}", run.stdout, run.stderr);
    for line in [
        "# église: verifyCounter",
        "| S1 | rejected: too many: at most 1 |",
    ] {
        assert!(run.stdout.contains(line), "no `{line}` in {}", run.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_html_writes_a_broken_model_and_an_unavailable_check() {
    let dir = package(
        "formal-html-lock",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", DOOR),
            ("src/lock.test.hex", VERIFY_LOCK),
        ],
    );
    let run = hex_verify(&dir, &["--html", "site"]);
    assert_eq!(run.status, 1, "{}\n{}", run.stdout, run.stderr);
    assert!(run.stderr.contains("is unavailable:"), "{}", run.stderr);
    assert!(
        run.stderr.contains("1 with problems, 1 failed"),
        "{}",
        run.stderr
    );
    let page = std::fs::read_to_string(dir.join("site/verifyBuggyLock.html")).unwrap();
    assert!(page.contains("broken"), "{page}");
    assert!(page.contains("id=\"s-0\""), "{page}");
    let missing = std::fs::read_to_string(dir.join("site/verifyChecksItsReport.html")).unwrap();
    assert!(missing.contains("unavailable"), "{missing}");
    let index = std::fs::read_to_string(dir.join("site/index.html")).unwrap();
    assert!(index.contains("unavailable"), "{index}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_html_omits_a_graph_past_thirty_five_thousand_states() {
    // 35,000 stored states fit in the file; 35,001 do not (FV28).
    let src = r#"
let verifyChain = () =>
  Formal.verify(
    ~init=0,
    ~actions=[0],
    ~step=(n, _) => Ok(n + 1),
    ~within=n => n < 35000,
    ~title="Chain",
  )
"#;
    let dir = package(
        "formal-html-chain",
        &[("src/main.hex", MAIN), ("src/chain.test.hex", src)],
    );
    let run = hex_verify(&dir, &["--html", "site"]);
    assert_eq!(run.status, 0, "{}\n{}", run.stdout, run.stderr);
    let page = std::fs::read_to_string(dir.join("site/verifyChain.html")).unwrap();
    assert!(page.contains("at most 35,000 states"), "{page}");
    assert!(page.contains("35001 states"), "{page}");
    assert!(!page.contains("id=\"s-0\""), "{page}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_play_serves_a_player_of_each_model_check() {
    // FV23, D267 (r), (s): the player calls the real `step` on every page,
    // and the trace is in the URL.
    let tests = format!("{WORLD}{VERIFY_DOOR}");
    let dir = package(
        "formal-play",
        &[
            ("src/main.hex", MAIN),
            ("src/door.hex", DOOR),
            ("src/door.test.hex", &tests),
            ("src/lock.hex", "pub let size = 1\n"),
            ("src/lock.test.hex", VERIFY_LOCK),
            ("src/tags.hex", "pub let size = 1\n"),
            ("src/tags.test.hex", VERIFY_TAGS),
            ("src/kick.hex", "pub let size = 1\n"),
            ("src/kick.test.hex", VERIFY_KICKS),
        ],
    );
    let player = play(&dir, &[]);
    // The check that fails a check of its own is unavailable; the others
    // play.
    assert!(
        player.printed.contains(
            "hex verify: verifyChecksItsReport (src/lock.test.hex:15:5) is unavailable: \
             src/lock.test.hex:18:3: Test.equal"
        ),
        "{}",
        player.printed
    );
    assert!(
        player.printed.ends_with(" (stop with Ctrl-C)\n")
            && player
                .printed
                .contains("hex verify: playing 7 models on http://127.0.0.1:"),
        "{}",
        player.printed
    );
    // FV29: `/` is a dashboard, with the side bar of every page.
    let (status, list) = get(&player, "/");
    assert_eq!(status, 200);
    assert!(list.starts_with("<!DOCTYPE html>"), "{list}");
    insta::assert_snapshot!("play_list", without_style(&list));
    for want in [
        // The side bar: the player, `/` marked, each check under its
        // module, a badge of its problems, an unavailable one said.
        // FV42: the package's name above the player's, and in the title.
        r#"<title>Models - formal-play</title>"#,
        r#"<nav class="side" aria-label="Models"><p class="brand"><strong class="app">formal-play</strong><span class="dim">hex verify --play</span></p><a href="/" aria-current="page">Models</a><p class="mod">Door</p>"#,
        r#"<a href="/verifyBuggyLock"><span>Buggy lock</span><span class="badge" title="1 problem">1</span></a>"#,
        r#"<a href="/verifyChecksItsReport"><span>verifyChecksItsReport</span><span class="dim">unavailable</span></a>"#,
        // The number cards.
        r#"<div class="stat"><span class="num">3</span><span class="dim">problems, in 3 models</span></div>"#,
        r#"<div class="stat"><span class="num">4/7</span><span class="dim">rules hold</span></div>"#,
        r#"<div class="stat"><span class="num">1/1</span><span class="dim">witnesses reached</span></div>"#,
        r#"<div class="stat"><span class="num">7</span><span class="dim">models, 1 unavailable</span></div>"#,
        // A card per check: module and function, title, chip, bounds.
        r#"<article class="card"><p class="crumb"><code>Door</code><span class="dim"> · </span><code>verifyDoor</code></p><h2><a href="/verifyDoor">Door</a></h2><p><span class="chip ok">no problems</span></p><p class="dim">every reachable state within ~within, 9 states and 48 steps</p></article>"#,
    ] {
        assert!(list.contains(want), "{want}: {list}");
    }
    assert!(!list.contains("<table"), "{list}");
    // The door at its start: the steps, with what step accepts there.
    let (status, start) = get(&player, "/verifyDoor");
    assert_eq!(status, 200);
    let text = page_text(&start);
    for want in [
        // D358: the head is the title and its chips; the rest is folded.
        "Door no problems every reachable state About this check Door · verifyDoor Formal.verify checked every reachable state within ~within",
        "0 start 2 choices",
        "status Shut",
        "shut true locked false opens 0",
        "The first state, ~init.",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    // FV43: rejected actions are not among the branches; the Map tab has
    // every action with its error.
    assert!(!text.contains("AlreadyShut"), "{text}");
    let (_, start_map) = get(&player, "/verifyDoor?tab=map");
    let text = page_text(section(&start_map, "actions"));
    for want in ["Close rejected: AlreadyShut", "Kick 0/2"] {
        assert!(text.contains(want), "{want}: {text}");
    }
    assert!(start.contains(r#"href="/verifyDoor?t=0""#), "{start}");
    // The model shown is marked in the side bar.
    assert!(
        start.contains(r#"<a href="/verifyDoor" aria-current="page"><span>Door</span></a>"#),
        "{start}"
    );
    // The Rules tab: each rule with the report's result, and here.
    let (status, rules) = get(&player, "/verifyDoor?tab=rules");
    assert_eq!(status, 200);
    let text = page_text(section(&rules, "rules"));
    for want in [
        "holds a locked door is shut (~always) ; in this state: holds",
        "holds only an unlocked door opens (~moves) ; no step taken yet",
        "holds can be opened (~alwaysReach) ; about the whole run, not one state",
        "Witnesses reached the door can be locked (~reach)",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    assert!(
        page_text(&rules).contains("In the first state, ~init (step 0 of 0 of the trace)."),
        "{rules}"
    );
    // One step: what it changed, and a rejection shown with its error.
    let (_, opened) = get(&player, "/verifyDoor?t=0");
    let text = page_text(&opened);
    assert!(
        text.contains("step 1, Open , changed: shut: true → false opens: 0 → 1"),
        "{text}"
    );
    let (_, opened_actions) = get(&player, "/verifyDoor?t=0&tab=map");
    let text = page_text(section(&opened_actions, "actions"));
    assert!(text.contains("Open rejected: AlreadyOpen"), "{text}");
    assert!(text.contains("Lock rejected: NotShut"), "{text}");
    insta::assert_snapshot!("play_door_opened", without_style(&opened));
    // Back by a shorter trace: the page of the trace's first step is the
    // same page.
    let (_, three) = get(&player, "/verifyDoor?t=0.1.0");
    assert!(
        three.contains(r#"<a href="/verifyDoor?t=0.1.0&amp;at=1" title="shut: true → false; opens: 0 → 1"><span class="n">1</span><code>Open</code></a>"#),
        "{three}"
    );
    assert!(page_text(&three).contains("opens 2"), "{three}");
    assert_eq!(get(&player, "/verifyDoor?t=0").1, opened);
    // FV26: a cursor in the trace. After 2 of its 3 steps the page is
    // about the state there; the step after it is ahead, and still a link.
    let (status, middle) = get(&player, "/verifyDoor?t=0.1.0&at=2");
    assert_eq!(status, 200);
    let text = page_text(&middle);
    assert!(text.contains("status Shut"), "{text}");
    assert!(
        text.contains("step 2, Close , changed: shut: false → true"),
        "{text}"
    );
    assert!(text.contains("step 2 of 3"), "{text}");
    for want in [
        // FV43: the tree of steps: the start, done and folded, the one the
        // page stands on open (what it changed as its tooltip), and ahead,
        // each a link; under each, what step accepts there, the action the
        // trace takes next marked.
        r#"<ol class="tree"><li class="node"><details><summary><a href="/verifyDoor?t=0.1.0&amp;at=0"><span class="n">0</span>start</a>"#,
        r#"<a class="action mono taken" href="/verifyDoor?t=0.1.0&amp;at=1" title="shut: true → false; opens: 0 → 1">Open</a>"#,
        r#"<li class="node now"><details open><summary><a href="/verifyDoor?t=0.1.0&amp;at=2" title="shut: false → true" aria-current="step"><span class="n">2</span><code>Close</code></a>"#,
        r#"<li class="node ahead"><details><summary><a href="/verifyDoor?t=0.1.0" title="shut: true → false; opens: 1 → 2"><span class="n">3</span><code>Open</code></a>"#,
        // The tabs keep the trace and the cursor; Play is shown.
        r#"<nav class="tabs" aria-label="Tabs"><a href="/verifyDoor?t=0.1.0&amp;at=2" aria-current="page">Play</a><a href="/verifyDoor?t=0.1.0&amp;at=2&amp;tab=problems">Problems</a><a href="/verifyDoor?t=0.1.0&amp;at=2&amp;tab=rules">Rules</a><a href="/verifyDoor?t=0.1.0&amp;at=2&amp;tab=map">Map</a></nav>"#,
        // Start, back, forward and end.
        r#"<a href="/verifyDoor?t=0.1.0&amp;at=0">start</a><a href="/verifyDoor?t=0.1.0&amp;at=1">back</a><a href="/verifyDoor?t=0.1.0">forward</a><a href="/verifyDoor?t=0.1.0">end</a>"#,
        // An action branches from here: the steps ahead are dropped.
        r#"href="/verifyDoor?t=0.1.2" title="locked: false → true">Lock</a>"#,
    ] {
        assert!(middle.contains(want), "{want}: {middle}");
    }
    insta::assert_snapshot!("play_door_cursor", without_style(&middle));
    // The Play tab has the diagram but not the table.
    assert!(!middle.contains("<table"), "{middle}");
    assert!(!middle.contains(r#"id="table""#), "{middle}");
    // A tab that is not one is Play.
    assert_eq!(get(&player, "/verifyDoor?t=0.1.0&at=2&tab=nope").1, middle);
    assert_eq!(get(&player, "/verifyDoor?t=0.1.0&at=2&tab=play").1, middle);
    // Each tab keeps the trace and the cursor, and is marked when shown.
    let (status, mapped) = get(&player, "/verifyDoor?t=0.1.0&at=2&tab=map");
    assert_eq!(status, 200);
    assert!(
        mapped.contains(
            r#"<a href="/verifyDoor?t=0.1.0&amp;at=2&amp;tab=map" aria-current="page">Map</a>"#
        ),
        "{mapped}"
    );
    assert!(
        page_text(&mapped).contains("In the state after step 2 of 3 of the trace."),
        "{mapped}"
    );
    for absent in [r#"id="trace""#, r#"id="state""#] {
        assert!(!mapped.contains(absent), "{absent}: {mapped}");
    }
    assert!(mapped.contains(r#"<section id="actions">"#), "{mapped}");
    // At the start and at the end, what does not apply is plain text.
    let (_, first) = get(&player, "/verifyDoor?t=0.1.0&at=0");
    assert!(
        first.contains(r#"<span class="dim">start</span><span class="dim">back</span><a href="/verifyDoor?t=0.1.0&amp;at=1">forward</a>"#),
        "{first}"
    );
    assert!(
        page_text(&first).contains("The first state, ~init."),
        "{first}"
    );
    let (_, last) = get(&player, "/verifyDoor?t=0.1.0");
    assert!(
        last.contains(r#"<span class="dim">forward</span><span class="dim">end</span>"#),
        "{last}"
    );
    // A bad cursor is said, and taken as the end of what replays.
    for (query, why) in [
        ("t=0.1&at=x", "at=\"x\" is not a number of steps"),
        ("t=0.1&at=-1", "at=\"-1\" is not a number of steps"),
        (
            "t=0.1&at=3",
            "at=3 is past the end: 2 steps of the trace replay",
        ),
        (
            "t=0.1.1&at=3",
            "at=3 is past the end: 2 steps of the trace replay",
        ),
    ] {
        let (status, page) = get(&player, &format!("/verifyDoor?{query}"));
        assert_eq!(status, 200);
        let text = page_text(&page);
        assert!(text.contains(why), "{query}: {text}");
        assert!(text.contains("step 2 of 2"), "{query}: {text}");
    }
    // A cursor on a trace that cannot be replayed to its end. The tabs keep
    // the whole trace asked for.
    let (_, stopped) = get(&player, "/verifyDoor?t=0.1.1&at=1");
    assert!(
        stopped.contains(r#"<a href="/verifyDoor?t=0.1.1&amp;at=1&amp;tab=rules">Rules</a>"#),
        "{stopped}"
    );
    let text = page_text(&stopped);
    assert!(
        text.contains("The trace cannot be replayed at step 3: step rejected Close: AlreadyShut"),
        "{text}"
    );
    assert!(text.contains("The steps before it replay."), "{text}");
    assert!(text.contains("step 1 of 2"), "{text}");
    // FV25: the table, on the Map tab, with the row of the current status
    // marked. In that row a status an action reaches from here is a link
    // that takes it, and stays on the Map tab.
    let table = section(&mapped, "table");
    assert!(
        table.contains(r#"<tr class="now" aria-current="true"><th class="now" aria-current="true" scope="row">Shut</th>"#),
        "{table}"
    );
    // A cell holds only where its moves went; the errors are its tooltip,
    // and a cell with no move is a dot.
    assert!(
        table.contains(
            r#"<td title="rejected: Locked"><a href="/verifyDoor?t=0.1.0&amp;tab=map">Open</a></td>"#
        ),
        "{table}"
    );
    assert!(
        table.contains(r#"<td><a href="/verifyDoor?t=0.1.2&amp;tab=map">Shut</a></td>"#),
        "{table}"
    );
    assert!(
        table.contains(r#"<td title="rejected: AlreadyShut"><span class="dim">·</span></td>"#),
        "{table}"
    );
    assert!(!page_text(table).contains("rejected"), "{table}");
    // The other rows are plain text.
    assert_eq!(table.matches("<a ").count(), 2, "{table}");
    let (_, followed) = get(&player, "/verifyDoor?t=0.1.2");
    let text = page_text(&followed);
    assert!(
        text.contains("status Shut") && text.contains("locked true"),
        "{text}"
    );
    let (_, opened_map) = get(&player, "/verifyDoor?t=0&tab=map");
    assert!(
        section(&opened_map, "table").contains(r#"<tr class="now" aria-current="true"><th class="now" aria-current="true" scope="row">Open</th>"#),
        "{opened_map}"
    );
    // The diagram, with the current status marked, and the one script, on
    // the Play tab and on the Map tab, after the table.
    let diagram = section(&middle, "diagram");
    assert!(
        diagram.contains(r#"<pre class="mermaid">stateDiagram-v2"#),
        "{diagram}"
    );
    assert!(
        diagram.contains("\n  class Shut current</pre>"),
        "{diagram}"
    );
    assert!(
        diagram.contains(r#"<script type="module">import mermaid from "https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.esm.min.mjs";"#),
        "{diagram}"
    );
    assert!(mapped.find(r#"id="table""#) < mapped.find(r#"id="diagram""#));
    assert!(
        section(&mapped, "diagram").contains("\n  class Shut current</pre>"),
        "{mapped}"
    );
    assert_eq!(mapped.matches("<script").count(), 2, "{mapped}");
    // The Problems and Rules tabs draw nothing, and have only their own
    // script.
    for tab in ["problems", "rules"] {
        let (_, other) = get(&player, &format!("/verifyDoor?t=0.1.0&at=2&tab={tab}"));
        assert_eq!(other.matches("<script").count(), 1, "{tab}: {other}");
        let body = other.split("</head>").nth(1).unwrap();
        assert!(!body.contains("mermaid"), "{tab}: {body}");
    }
    assert_eq!(
        middle.matches(r#"<script type="module">"#).count(),
        1,
        "{middle}"
    );
    // The only other script is the page's own, in the head: it keeps the
    // reader's place when a link of the same model is followed, and asks
    // for nothing.
    let head = middle.split("</head>").next().unwrap();
    let own = &head[head.find("<script>").expect("the page's own script")..];
    assert!(own.contains("sessionStorage"), "{own}");
    assert!(!own.contains("http") && !own.contains("import"), "{own}");
    assert_eq!(middle.matches("<script").count(), 2, "{middle}");
    // A model without a status has neither, and makes no request, on any
    // tab.
    for tab in ["", "&tab=map"] {
        let (_, plain) = get(&player, &format!("/verifyDoorWithoutAStatus?t=0{tab}"));
        let plain = plain.split("</head>").nth(1).unwrap();
        for absent in [
            "<script",
            "mermaid",
            r#"id="table""#,
            r#"id="diagram""#,
            "http",
        ] {
            assert!(!plain.contains(absent), "{tab}: {absent}: {plain}");
        }
    }
    // The Problems tab: the witness the door reached, a card with its
    // trace as a strip of links to the Play tab, and "play it".
    let (_, start_problems) = get(&player, "/verifyDoor?tab=problems");
    let problems = section(&start_problems, "problems");
    assert!(
        problems.contains(r#"<article class="card"><h3>witness "the door can be locked" <span class="chip ok">~reach</span></h3><p class="ok">witness "the door can be locked" is reached after 1 step</p><ol class="strip"><li class="step"><a href="/verifyDoor?t=2&amp;at=0"><span class="n">0</span>start</a></li><li class="step" title="locked: false → true"><a href="/verifyDoor?t=2"><span class="n">1</span><code>Lock</code></a></li></ol><p><a href="/verifyDoor?t=2">play it</a></p></article>"#),
        "{problems}"
    );
    let (_, locked) = get(&player, "/verifyDoor?t=2");
    assert!(
        page_text(&locked).contains("This is the trace of witness \"the door can be locked\"."),
        "{locked}"
    );
    // A rule of `~always` broken in the state reached.
    let (status, broken) = get(&player, "/verifyBuggyLock?t=0.2");
    assert_eq!(status, 200);
    let text = page_text(&broken);
    assert!(
        text.contains("Broken here: a locked door is shut ( see Rules )"),
        "{text}"
    );
    assert!(
        broken.contains(r#"<a href="/verifyBuggyLock?t=0.2&amp;tab=rules">see Rules</a>"#),
        "{broken}"
    );
    assert!(text.contains("status Locked"), "{text}");
    insta::assert_snapshot!("play_buggy_lock_broken", without_style(&broken));
    let (_, broken_rules) = get(&player, "/verifyBuggyLock?t=0.2&tab=rules");
    assert!(
        page_text(&broken_rules).contains(
            "broken after 2 steps a locked door is shut (~always) ; in this state: broken"
        ),
        "{broken_rules}"
    );
    // FV26: the problem is listed with a link to its trace, on its
    // Problems tab (badged) and on the dashboard, and the page of that
    // trace says whose it is.
    let (_, lock) = get(&player, "/verifyBuggyLock?tab=problems");
    assert!(
        lock.contains(r#"<a href="/verifyBuggyLock?tab=problems" aria-current="page">Problems <span class="badge" title="1 problem">1</span></a>"#),
        "{lock}"
    );
    let problems = section(&lock, "problems");
    for want in [
        r#"<h3>rule "a locked door is shut" <span class="chip bad">~always</span></h3><p class="bad">rule "a locked door is shut" is broken after 2 steps</p>"#,
        r#"<a href="/verifyBuggyLock?t=0.2&amp;at=1"><span class="n">1</span><code>Open</code></a>"#,
        r#"<a href="/verifyBuggyLock?t=0.2"><span class="n">2</span><code>Lock</code></a>"#,
        r#"<p><a href="/verifyBuggyLock?t=0.2">play it</a></p>"#,
    ] {
        assert!(problems.contains(want), "{want}: {problems}");
    }
    assert!(
        page_text(&broken).contains("This is the trace of rule \"a locked door is shut\"."),
        "{broken}"
    );
    assert!(
        list.contains(r#"<a class="chip bad" href="/verifyBuggyLock?tab=problems">1 problem</a>"#),
        "{list}"
    );
    // A step problem loads the trace to the state before the step, where
    // the action is shown rejected.
    let (_, kicks_problems) = get(&player, "/verifyKicks?tab=problems");
    let problems = section(&kicks_problems, "problems");
    assert!(
        problems.contains(r#"<p class="bad">rule "a kick is accepted" is broken by step 1, which was rejected with Never</p><ol class="strip"><li class="step"><a href="/verifyKicks"><span class="n">0</span>start</a></li><li class="fails" title="step does not take it"><span><span class="n">1</span><code>Kick(1)</code></span></li></ol><p><a href="/verifyKicks">play to the step before it</a><span class="dim">, where </span><code>Kick(1)</code><span class="dim"> fails</span></p>"#),
        "{problems}"
    );
    let (_, kicks) = get(&player, "/verifyKicks");
    let text = page_text(&kicks);
    assert!(
        text.contains("This is the trace of rule \"a kick is accepted\"."),
        "{text}"
    );
    let (_, kicks_map) = get(&player, "/verifyKicks?tab=map");
    let text = page_text(section(&kicks_map, "actions"));
    assert!(text.contains("Kick(1) rejected: Never"), "{text}");
    // Played on past `~within`, a status the report did not reach: no row
    // is marked, and the diagram marks nothing.
    let (_, far) = get(&player, "/verifyKicks?t=0.1.0.1.0");
    let text = page_text(&far);
    assert!(text.contains("status Opens3"), "{text}");
    assert!(
        text.contains("The report did not reach the status Opens3, so the diagram marks none."),
        "{text}"
    );
    let (_, far_map) = get(&player, "/verifyKicks?t=0.1.0.1.0&tab=map");
    assert!(
        page_text(&far_map)
            .contains("The report did not reach the status Opens3, so no row is marked."),
        "{far_map}"
    );
    assert!(
        !far_map.contains(r#"class="now" aria-current="true""#),
        "{far_map}"
    );
    assert!(!far.contains(r#"class="now" aria-current="true""#), "{far}");
    assert!(!far.contains("class Opens3"), "{far}");
    assert!(
        section(&kicks, "diagram").contains("class Opens0 current"),
        "{kicks}"
    );
    // With `~canon`, a problem's trace may not replay through `step`: the
    // page says where, as for any trace.
    let (_, forgetful) = get(&player, "/verifyForgetful?tab=problems");
    assert!(
        section(&forgetful, "problems").contains(r#"<a href="/verifyForgetful?t=0.0">play it</a>"#),
        "{forgetful}"
    );
    let (status, canon) = get(&player, "/verifyForgetful?t=0.0");
    assert_eq!(status, 200);
    let text = page_text(&canon);
    for want in [
        "This is the trace of rule \"opened at most once\".",
        "The trace cannot be replayed at step 2: step rejected Open: AlreadyOpen",
        "step 1 of 1",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    // What a state, an action or an error prints is escaped.
    let (_, tags) = get(&player, "/verifyTags?t=0.0");
    assert!(!tags.contains("<b>") && !tags.contains("<i>"), "{tags}");
    assert!(
        tags.contains("&lt;b&gt;&lt;i&gt;&amp;&lt;i&gt;&amp;"),
        "{tags}"
    );
    let (_, tags_map) = get(&player, "/verifyTags?t=0.0&tab=map");
    assert!(
        !tags_map.contains("<b>") && !tags_map.contains("<i>"),
        "{tags_map}"
    );
    assert!(tags_map.contains("rejected: &lt;/p&gt;"), "{tags_map}");
    // Outside `~within`: said, and still played.
    let (_, outside) = get(&player, "/verifyDoor?t=0.1.0.1.0.1");
    let text = page_text(&outside);
    assert!(text.contains("outside ~within"), "{text}");
    assert!(text.contains("opens 3"), "{text}");
    // A trace that cannot be replayed: where, why, and the valid prefix.
    for (trace, why) in [
        ("0.0", "at step 2: step rejected Open: AlreadyOpen"),
        (
            "0.9",
            "at step 2: there is no action 9: ~actions has 6, numbered from 0",
        ),
        ("0.x", "at step 2: \"x\" is not a position in ~actions"),
    ] {
        let (status, page) = get(&player, &format!("/verifyDoor?t={trace}"));
        assert_eq!(status, 200);
        let text = page_text(&page);
        assert!(
            text.contains(&format!("The trace cannot be replayed {why}")),
            "{text}"
        );
        assert!(
            text.contains("The state shown is the one after step 1."),
            "{text}"
        );
        assert!(
            page.contains(r#"<a href="/verifyDoor?t=0">Go on from there</a>"#),
            "{page}"
        );
    }
    // An unavailable check says why; an unknown one is not found.
    let (status, unavailable) = get(&player, "/verifyChecksItsReport");
    assert_eq!(status, 200);
    assert!(page_text(&unavailable).contains("This model check is unavailable"));
    assert!(
        unavailable.contains(r#"<a href="/verifyChecksItsReport" aria-current="page">"#),
        "{unavailable}"
    );
    assert!(!unavailable.contains(r#"class="tabs""#), "{unavailable}");
    let (status, missing) = get(&player, "/verifyNothing");
    assert_eq!(status, 404);
    assert!(page_text(&missing).contains("No model check is named \"verifyNothing\"."));
    drop(player);
    // A module named picks its model checks, as under `hex verify`.
    let lock = play(&dir, &["Lock"]);
    assert!(
        lock.printed.contains("playing 2 models"),
        "{}",
        lock.printed
    );
    assert_eq!(get(&lock, "/verifyDoor").0, 404);
    drop(lock);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A hall with a door and a light: the door opens only when the light is
/// on. Two machines in one state, for `~views` (D267 (y), FV27).
const HALL: &str = r#"pub type t = {shut: bool, lit: bool}

pub type action = Open | Close | Switch

pub type error = Dark | AlreadyOpen | AlreadyShut

pub let make = (): t => {shut: true, lit: false}

pub let step = (h: t, a: action): result<t, error> =>
  switch a {
  | Open if !h.lit => Error(Dark)
  | Open if !h.shut => Error(AlreadyOpen)
  | Open => Ok({...h, shut: false})
  | Close if h.shut => Error(AlreadyShut)
  | Close => Ok({...h, shut: true})
  | Switch => Ok({...h, lit: !h.lit})
  }
"#;

/// The hall with a view of the door and one of the light, without a status
/// and with one; and what `verify` and the readers do with views.
const VERIFY_HALL: &str = r###"let actions = [Open, Close, Switch]

let door = (h: t) => if h.shut { "Shut" } else { "Open" }

let light = (h: t) => if h.lit { "On" } else { "Off" }

let verifyHall = () =>
  Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~views=[("door", door), ("light", light)],
    ~title="Hall",
  )

let verifyHallWithAStatus = () =>
  Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~status=h => `${door(h)}${light(h)}`,
    ~views=[("door", door), ("light", light)],
  )

let message = (f: () => 'b): result<unit, string> =>
  Task.isolate(f)->Result.map(_ => ())->Result.mapError(p => p.message)

let testTwoViewsOfOneNameAreAMistake = () =>
  Test.equal(
    message(
      () => Formal.verify(~init=make(), ~actions, ~step, ~views=[("door", door), ("door", light)]),
    ),
    Error("Formal.verify: two views of ~views are named \"door\": give each view a name of its own"),
  )

let testAViewWithNoNameIsAMistake = () =>
  Test.equal(
    message(() => Formal.verify(~init=make(), ~actions, ~step, ~views=[("", door)])),
    Error("Formal.verify: a view of ~views has an empty name: give each view a name, which heads its part of the page"),
  )

let testTheReadersDrawByAView = () => {
  let report = verifyHall()
  Test.equal(
    message(() => Formal.table(report)),
    Error("Formal.table needs the status of a state to draw by: pass ~status to Formal.verify, or to Formal.table. The report has views (\"door\", \"light\"): to draw by one, pass its function as ~status"),
  )
  let page = Formal.page(report)
  Test.equal(page->String.includes("\n## Table\n"), false)
  // A view draws only its moves (D267 (z)); a reader given a view's
  // function draws it as a status, every step and every outcome.
  Test.equal(page->String.includes(`### Table\n\n| | Open | Close |\n`), true)
  Test.equal(page->String.includes(`### Table\n\n| | Switch |\n`), true)
  Test.equal(page->String.includes("On --> On"), false)
  Test.equal(Formal.table(report, ~status=door)->String.includes("| | Open | Close | Switch |\n"), true)
  Test.equal(Formal.diagram(report, ~status=light)->String.includes("On --> On: Open, Close\n"), true)
}
"###;

#[test]
fn formal_views_draw_each_machine_of_a_model() {
    // FV27, D267 (y): `~views` gives a model of several machines a table
    // and a diagram per machine, on the page, in the JSON and in the
    // player, side by side.
    let dir = package(
        "formal-views",
        &[
            ("src/main.hex", MAIN),
            ("src/hall.hex", HALL),
            ("src/hall.test.hex", VERIFY_HALL),
        ],
    );
    let tested = hex_test(&dir);
    assert_eq!(tested.status, 0, "{}", tested.stdout);
    assert!(
        tested
            .stdout
            .ends_with("ok    formal-views  5 tests  <t>\n"),
        "{}",
        tested.stdout
    );
    // The page: a part per view, in the order given, after the table and
    // the diagram of `~status` when there is one.
    let pages = hex_verify(&dir, &[]);
    assert_eq!(pages.status, 0, "{}", pages.stderr);
    insta::assert_snapshot!("verify_hall", pages.stdout);
    // The JSON: `views`, about each view, beside what is about `~status`.
    let json = hex_verify(&dir, &["--json"]);
    assert_eq!(json.status, 0, "{}", json.stderr);
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let checks = value["checks"].as_array().unwrap();
    let names = |check: &serde_json::Value| -> Vec<String> {
        (check["views"].as_array().unwrap().iter())
            .map(|v| v["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(&checks[0]), ["door", "light"]);
    assert_eq!(names(&checks[1]), ["door", "light"]);
    assert!(checks[0]["statuses"].is_null() && checks[0]["table"].is_null());
    assert_eq!(checks[1]["statuses"][0], "ShutOff");
    let door = &checks[0]["views"][0];
    assert_eq!(door["statuses"], serde_json::json!(["Shut", "Open"]));
    // Only the moves that change the view's status (D267 (z)).
    assert_eq!(
        door["moves"],
        serde_json::json!([
            {"from": "Shut", "action": "Open", "to": "Open"},
            {"from": "Open", "action": "Close", "to": "Shut"},
        ])
    );
    let light = &checks[1]["views"][1];
    assert_eq!(light["statuses"], serde_json::json!(["Off", "On"]));
    assert_eq!(
        light["moves"],
        serde_json::json!([
            {"from": "Off", "action": "Switch", "to": "On"},
            {"from": "On", "action": "Switch", "to": "Off"},
        ])
    );
    // With `~status` too, its moves are those of every accepted step.
    assert!(
        checks[1]["moves"].as_array().unwrap().len() == 7,
        "{}",
        checks[1]
    );
    // A view's table and diagram are those of its part of the page.
    for field in ["table", "diagram"] {
        assert!(
            pages.stdout.contains(light[field].as_str().unwrap()),
            "{field}: {light}"
        );
    }
    // The player: the status of each view in the state, and a panel per
    // view, each with its own current row, links and diagram.
    let player = play(&dir, &[]);
    let (status, played) = get(&player, "/verifyHall?t=2");
    assert_eq!(status, 200);
    let text = page_text(section(&played, "state"));
    assert!(text.contains("door: Shut light: On"), "{text}");
    // FV29: the Play tab has a small diagram per view, one under the
    // other, headed by its name and its current status; no table.
    assert!(
        played.contains(r#"<section id="views"><h2>Views</h2><div class="views stack"><section id="view-0"><h3>door <span class="chip">Shut</span></h3><pre class="mermaid">"#),
        "{played}"
    );
    assert!(
        section(&played, "view-1")
            .starts_with(r#"<section id="view-1"><h3>light <span class="chip">On</span></h3>"#),
        "{played}"
    );
    assert!(
        section(&played, "view-1").contains("\n  class On current</pre>"),
        "{played}"
    );
    assert!(!played.contains("<table"), "{played}");
    assert_eq!(
        played.matches(r#"<script type="module">"#).count(),
        1,
        "{played}"
    );
    // The Map tab has the panels with their tables.
    let (status, lit) = get(&player, "/verifyHall?t=2&tab=map");
    assert_eq!(status, 200);
    for absent in [r#"id="table""#, r#"id="diagram""#, r#"id="view-status""#] {
        assert!(!lit.contains(absent), "{absent}: {lit}");
    }
    assert!(
        lit.contains(r#"<section id="views"><h2>Views</h2>"#),
        "{lit}"
    );
    let door = section(&lit, "view-0");
    let light = section(&lit, "view-1");
    assert!(
        door.starts_with(r#"<section id="view-0"><h3>door</h3>"#),
        "{door}"
    );
    assert!(
        light.starts_with(r#"<section id="view-1"><h3>light</h3>"#),
        "{light}"
    );
    let marked = |row: &str| {
        format!(
            r#"<tr class="now" aria-current="true"><th class="now" aria-current="true" scope="row">{row}</th>"#
        )
    };
    assert!(door.contains(&marked("Shut")), "{door}");
    assert!(light.contains(&marked("On")), "{light}");
    assert!(door.contains("\n  class Shut current</pre>"), "{door}");
    assert!(light.contains("\n  class On current</pre>"), "{light}");
    // In the door's row, the light is on, so `Open` opens the door; the
    // light's table has only `Switch`, which switches it off. A view's
    // cells say no rejection (D267 (z)).
    assert!(
        door.contains(r#"<td><a href="/verifyHall?t=2.0&amp;tab=map">Open</a></td>"#),
        "{door}"
    );
    assert!(
        light.contains(r#"<td><a href="/verifyHall?t=2.2&amp;tab=map">Off</a></td>"#),
        "{light}"
    );
    assert!(!light.contains(">Open</th>"), "{light}");
    for panel in [door, light] {
        assert!(!panel.contains(r#"title="rejected"#), "{panel}");
    }
    assert!(
        lit.contains("A dot: it does not move it from there."),
        "{lit}"
    );
    // Followed, the door's link opens the door and the light stays on; the
    // light's switches it off and the door stays shut.
    let (_, opened) = get(&player, "/verifyHall?t=2.0");
    let text = page_text(section(&opened, "state"));
    assert!(text.contains("door: Open light: On"), "{text}");
    let (_, opened_map) = get(&player, "/verifyHall?t=2.0&tab=map");
    assert!(
        section(&opened_map, "view-0").contains(&marked("Open")),
        "{opened_map}"
    );
    let (_, dark) = get(&player, "/verifyHall?t=2.2");
    let text = page_text(section(&dark, "state"));
    assert!(text.contains("door: Shut light: Off"), "{text}");
    assert!(
        section(&dark, "view-1").contains("class Off current"),
        "{dark}"
    );
    // One script draws every diagram; the other is the page's own.
    assert_eq!(lit.matches(r#"<script type="module">"#).count(), 1, "{lit}");
    assert_eq!(lit.matches("<script").count(), 2, "{lit}");
    assert!(lit.find(r#"id="view-1""#) < lit.find(r#"<script type="module">"#));
    // With `~status` too, its panel comes first, titled "status".
    let (_, both_played) = get(&player, "/verifyHallWithAStatus?t=2");
    let text = page_text(section(&both_played, "state"));
    assert!(
        text.contains("status ShutOn door: Shut light: On"),
        "{text}"
    );
    assert!(
        section(&both_played, "view-status").starts_with(
            r#"<section id="view-status"><h3>status <span class="chip">ShutOn</span></h3>"#
        ),
        "{both_played}"
    );
    let (_, both) = get(&player, "/verifyHallWithAStatus?t=2&tab=map");
    let status = section(&both, "view-status");
    assert!(
        status.starts_with(r#"<section id="view-status"><h3>status</h3>"#),
        "{status}"
    );
    assert!(status.contains(&marked("ShutOn")), "{status}");
    assert!(
        status
            .contains(r#"<td><a href="/verifyHallWithAStatus?t=2.0&amp;tab=map">OpenOn</a></td>"#),
        "{status}"
    );
    // The status panel keeps every outcome, and says so.
    assert!(
        status.contains(r#"<td title="rejected: AlreadyShut">"#),
        "{status}"
    );
    assert!(
        status.contains("A dot: none is accepted there (hover for the errors)."),
        "{status}"
    );
    assert!(both.find(r#"id="view-status""#) < both.find(r#"id="view-0""#));
    assert!(!both.contains(r#"id="table""#), "{both}");
    assert_eq!(
        both.matches(r#"<script type="module">"#).count(),
        1,
        "{both}"
    );
    drop(player);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A desk whose actions nest three constructors deep, one carrying a string
/// with upper case words and a parenthesis, for what a view draws.
const DESK: &str = r#"pub type t = {one: bool, two: bool, said: bool}

pub type op = Open | Close

pub type request = OnTicket(int, op) | Say(string)

pub type action = Front(string, request) | Back(request)

pub type error = AlreadyOpen | AlreadyShut

pub let make = (): t => {one: false, two: false, said: false}

let ticket = (d: t, n: int, o: op): result<t, error> => {
  let now = if n == 1 { d.one } else { d.two }
  switch o {
  | Open if now => Error(AlreadyOpen)
  | Close if !now => Error(AlreadyShut)
  | _ => {
    let next = o == Open
    Ok(if n == 1 { {...d, one: next} } else { {...d, two: next} })
  }
  }
}

pub let step = (d: t, a: action): result<t, error> =>
  switch a {
  | Front(_, OnTicket(n, o)) | Back(OnTicket(n, o)) => ticket(d, n, o)
  | Front(_, Say(_)) | Back(Say(_)) => Ok({...d, said: true})
  }
"#;

/// Ticket 2's opening comes first, so that a link of ticket 1's table
/// must skip it.
const VERIFY_DESK: &str = r###"let actions = [
  Front("s1", OnTicket(2, Open)),
  Front("s1", OnTicket(1, Open)),
  Front("s1", OnTicket(1, Close)),
  Back(OnTicket(1, Close)),
  Front("s1", Say("Hello (World) Again")),
  Back(Say("X")),
]

let verifyDesk = () =>
  Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~views=[
      ("ticket 1", d => if d.one { "Open" } else { "Shut" }),
      ("chat", d => if d.said { "Said" } else { "Quiet" }),
      ("desk", _ => "Desk"),
    ],
    ~title="Desk",
  )
"###;

#[test]
fn formal_views_draw_only_their_moves() {
    // FV27b, D267 (z): a view draws only the steps that change its status,
    // in columns named by the action's constructor path, a column that
    // never moves it left out; no rejection, no panic, no arrow to itself.
    let dir = package(
        "formal-desk",
        &[
            ("src/main.hex", MAIN),
            ("src/desk.hex", DESK),
            ("src/desk.test.hex", VERIFY_DESK),
        ],
    );
    let pages = hex_verify(&dir, &[]);
    assert_eq!(pages.status, 0, "{}", pages.stderr);
    insta::assert_snapshot!("verify_desk", pages.stdout);
    let page = &pages.stdout;
    assert!(
        page.contains("| | Front OnTicket Open | Front OnTicket Close | Back OnTicket Close |\n"),
        "{page}"
    );
    assert!(page.contains("| | Front Say | Back Say |\n"), "{page}");
    // A view nothing moves has a table with no action column.
    assert!(page.contains("| |\n|---|\n| Desk |\n"), "{page}");
    assert!(!page.contains("rejected"), "{page}");
    assert!(!page.contains("Said --> Said"), "{page}");
    assert!(!page.contains("Shut --> Shut"), "{page}");
    assert!(!page.contains("Hello"), "{page}");
    // The JSON: the same moves, named by their path.
    let json = hex_verify(&dir, &["--json"]);
    assert_eq!(json.status, 0, "{}", json.stderr);
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let views = &value["checks"][0]["views"];
    assert_eq!(
        views[0]["moves"],
        serde_json::json!([
            {"from": "Shut", "action": "Front OnTicket Open", "to": "Open"},
            {"from": "Open", "action": "Front OnTicket Close", "to": "Shut"},
            {"from": "Open", "action": "Back OnTicket Close", "to": "Shut"},
        ])
    );
    assert_eq!(
        views[1]["moves"],
        serde_json::json!([
            {"from": "Quiet", "action": "Front Say", "to": "Said"},
            {"from": "Quiet", "action": "Back Say", "to": "Said"},
        ])
    );
    assert_eq!(views[2]["moves"], serde_json::json!([]));
    assert!(
        page.contains(views[0]["table"].as_str().unwrap()),
        "{views}"
    );
    // The player: in ticket 1's row `Shut`, the link of `Front OnTicket
    // Open` takes ticket 1's opening (action 1), not ticket 2's (action 0),
    // which leaves ticket 1 shut.
    let player = play(&dir, &[]);
    let (status, lit) = get(&player, "/verifyDesk?tab=map");
    assert_eq!(status, 200);
    let ticket = section(&lit, "view-0");
    assert!(
        ticket.contains(r#"<th scope="col">Front OnTicket Open</th>"#),
        "{ticket}"
    );
    assert!(
        ticket.contains(r#"<td><a href="/verifyDesk?t=1&amp;tab=map">Open</a></td>"#),
        "{ticket}"
    );
    assert!(!ticket.contains(r#"title="rejected"#), "{ticket}");
    let chat = section(&lit, "view-1");
    assert!(
        chat.contains(r#"<td><a href="/verifyDesk?t=4&amp;tab=map">Said</a></td>"#),
        "{chat}"
    );
    // Away from the current row, an empty cell is a dim dot.
    assert!(
        ticket.contains(r#"<td><span class="dim">·</span></td>"#),
        "{ticket}"
    );
    drop(player);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The desk with `~column`: a ticket opened or closed from the front or
/// the back is one column, and the closing's meaning is the back's, the
/// first of its actions that has one.
const DESK_COLUMNS: &str = r###"
let column = (a: action): string => {
  let request = switch a {
  | Front(_, r) => r
  | Back(r) => r
  }
  switch request {
  | OnTicket(_, Open) => "Open"
  | OnTicket(_, Close) => "Close"
  | Say(_) => "Say"
  }
}

let doc = (a: action): option<string> =>
  switch a {
  | Back(OnTicket(_, Close)) => Some("Closes a ticket")
  | _ => None
  }

let verifyColumns = () =>
  Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~status=d => if d.one { "One" } else { "None" },
    ~views=[
      ("ticket 1", d => if d.one { "Open" } else { "Shut" }),
      ("chat", d => if d.said { "Said" } else { "Quiet" }),
    ],
    ~column,
    ~actionDoc=doc,
    ~title="Columns",
  )

let said = (d: t) => if d.said { "Said" } else { "Quiet" }

let testAPanicInColumnIsAProblem = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~column=a => if a == Back(Say("X")) { panic("no column") } else { column(a) },
  )
  Test.equal(
    Formal.problems(report)->Array.map(p => (p.rule, p.kind, p.message)),
    [
      (
        "~column",
        Formal.Panic,
        "~column panicked on action Back(Say(\"X\")): no column",
      ),
    ],
  )
  // The action it panicked on keeps its constructor.
  let table = Formal.table(report, ~status=said)
  Test.equal(table->String.startsWith("| | Open | Close | Say | Back |\n"), true)
  Test.equal(Formal.bounds(report).neverAccepted, [])
}

let testALabelWinsOverColumn = () => {
  let report = Formal.verify(~init=make(), ~actions, ~step, ~column)
  let drawn = Formal.diagram(report, ~status=said)
  Test.equal(drawn->String.includes("Quiet --> Said: Say\n"), true)
  let labelled = Formal.diagram(report, ~status=said, ~label=_ => "any")
  Test.equal(labelled->String.includes("Quiet --> Said: any\n"), true)
}

let testASampleHasColumns = () => {
  let report = Formal.sample(~init=make(), ~actions, ~step, ~column, ~runs=5)
  let table = Formal.table(report, ~status=said)
  Test.equal(table->String.startsWith("| | Open | Close | Say |\n"), true)
}
"###;

#[test]
fn formal_column_names_the_columns_of_actions() {
    // FV37, D357 (c): `~column` names each action's column in the table of
    // `~status` and in each view, the arrows of the diagrams, the page's
    // `## Actions` with the first meaning of each column, the JSON, and
    // the groups and links of the player. A panic in it is a problem.
    let tests = format!("{VERIFY_DESK}{DESK_COLUMNS}");
    let dir = package(
        "formal-desk-columns",
        &[
            ("src/main.hex", MAIN),
            ("src/desk.hex", DESK),
            ("src/desk.test.hex", &tests),
        ],
    );
    let run = hex_test(&dir);
    assert_eq!(run.status, 0, "{}{}", run.stdout, run.stderr);
    assert!(
        run.stdout.contains("ok    formal-desk-columns  5 tests"),
        "{}",
        run.stdout
    );
    let pages = hex_verify(&dir, &[]);
    assert_eq!(pages.status, 0, "{}", pages.stderr);
    let at = pages
        .stdout
        .find("# Columns")
        .expect("the page of verifyColumns");
    let page = &pages.stdout[at..];
    insta::assert_snapshot!("verify_columns", page);
    // Without `~column`, the desk is drawn as before.
    assert!(
        pages.stdout[..at]
            .contains("| | Front OnTicket Open | Front OnTicket Close | Back OnTicket Close |\n"),
        "{}",
        pages.stdout
    );
    assert!(page.contains("| | Open | Close | Say |\n"), "{page}");
    assert!(page.contains("| | Open | Close |\n"), "{page}");
    assert!(page.contains("| Close | Closes a ticket |\n"), "{page}");
    assert!(page.contains("  Open --> Shut: Close\n"), "{page}");
    let json = hex_verify(&dir, &["--json"]);
    assert_eq!(json.status, 0, "{}", json.stderr);
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let check = &value["checks"][1];
    assert_eq!(check["function"], "verifyColumns");
    assert_eq!(
        check["views"][0]["moves"],
        serde_json::json!([
            {"from": "Shut", "action": "Open", "to": "Open"},
            {"from": "Open", "action": "Close", "to": "Shut"},
        ])
    );
    assert_eq!(
        check["actionDocs"],
        serde_json::json!([
            {"name": "Open", "doc": null},
            {"name": "Close", "doc": "Closes a ticket"},
            {"name": "Say", "doc": null},
        ])
    );
    assert_eq!(check["bounds"]["neverAccepted"], serde_json::json!([]));
    // The player groups the actions by column, and a link of a column
    // takes the first of its actions that moves the view so: ticket 1's
    // closing is action 2, from the front.
    let player = play(&dir, &[]);
    let (status, map) = get(&player, "/verifyColumns?t=1&tab=map");
    assert_eq!(status, 200);
    let actions = section(&map, "actions");
    assert!(actions.contains("grouped by ~column."), "{actions}");
    assert!(
        actions.contains(r#"<span class="name" title="Closes a ticket">Close<span class="dim"> 2/2</span></span>"#),
        "{actions}"
    );
    let ticket = section(&map, "view-0");
    assert!(ticket.contains(r#"<th scope="col">Close</th>"#), "{ticket}");
    assert!(
        ticket.contains(r#"<td><a href="/verifyColumns?t=1.2&amp;tab=map">Shut</a></td>"#),
        "{ticket}"
    );
    let status_panel = section(&map, "view-status");
    assert!(
        status_panel.contains(r#"<th scope="col" title="Closes a ticket">Close</th>"#),
        "{status_panel}"
    );
    let (_, start) = get(&player, "/verifyColumns");
    let tree = section(&start, "trace");
    assert!(tree.contains(r#"<span class="name">Open</span>"#), "{tree}");
    assert!(
        !tree.contains(r#"<span class="name">Front</span>"#),
        "{tree}"
    );
    // The desk without `~column` still groups by constructor.
    let (_, desk) = get(&player, "/verifyDesk?tab=map");
    assert!(
        section(&desk, "actions").contains("grouped by constructor."),
        "{desk}"
    );
    drop(player);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_play_on_the_examples() {
    // FV23: both examples start and serve the list and a model's page.
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/formal");
    for (name, models, slug, wants, rules) in [
        (
            "order",
            3,
            "verifyRulesHoldInEveryReachableOrder?t=49.2.34",
            vec![
                "status Paid",
                "step 3, PaymentConfirmed(Provider) , changed:",
                "Claim(Guest(\"s1\"), 1)",
            ],
            "holds money stays in bounds",
        ),
        (
            "jsonstore",
            5,
            "verifyRulesHold",
            vec!["The first state, ~init."],
            "holds nothing comes from the future",
        ),
    ] {
        let dir =
            std::env::temp_dir().join(format!("hex-formal-{}-play-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        copy_package(&examples.join(name), &dir);
        let player = play(&dir, &[]);
        assert!(
            player.printed.contains(&format!("playing {models} models")),
            "{name}: {}",
            player.printed
        );
        let (status, list) = get(&player, "/");
        assert_eq!(status, 200, "{name}");
        assert!(!page_text(&list).contains("unavailable"), "{name}: {list}");
        let (status, page) = get(&player, &format!("/{slug}"));
        assert_eq!(status, 200, "{name}");
        let text = page_text(&page);
        for want in wants {
            assert!(text.contains(want), "{name}: {want}: {text}");
        }
        let join = if slug.contains('?') { '&' } else { '?' };
        // FV38: the actions of a paid order, on the Map tab (FV43), those
        // accepted first and the groups that are all rejected folded; and
        // its steps on Play, each with the branches step accepts there.
        if name == "order" {
            let steps = section(&page, "trace").replace("><", ">\n<");
            insta::assert_snapshot!("play_order_steps", steps);
            let (_, map) = get(&player, &format!("/{slug}{join}tab=map"));
            let actions = section(&map, "actions").replace("><", ">\n<");
            insta::assert_snapshot!("play_order_actions", actions);
        }
        // D358 (c): `order` has no `~screen`, so `/` is the list of models;
        // `jsonstore`'s `App` has one, so `/` opens on its screens, each a
        // link to the model of its module, and its page has the map with
        // the screen it stands on.
        if name == "order" {
            assert!(list.contains("<h1>Models</h1>"), "{list}");
            assert!(!list.contains(r#"id="screen""#), "{list}");
        } else {
            let screens = section(&list, "screen");
            for want in [
                r#"<h1>jsonstore</h1>"#,
                r#"<details class="more"><summary>All models (5)</summary>"#,
            ] {
                assert!(list.contains(want), "{want}: {list}");
            }
            for want in [
                r#"<li class="now"><span class="screen"><a href="/verifyRulesHoldInEverySession">Session</a></span> <span class="chip">start</span><ul><li><code>[Login]</code><span class="dim"> → </span><a href="/verifyRulesHold">Trail</a></li></ul></li>"#,
                r#"<li><span class="screen"><a href="/verifyRulesHold">Trail</a></span><ul><li><code>[Logout]</code><span class="dim"> → </span><a href="/verifyRulesHoldInEverySession">Session</a></li></ul></li>"#,
                "  Session --&gt; Trail: Login\n  Trail --&gt; Session: Logout\n",
            ] {
                assert!(screens.contains(want), "{want}: {screens}");
            }
            let (_, app) = get(&player, "/verifyRulesHoldAcrossModules?t=0");
            assert!(page_text(&app).contains("screen Trail"), "{app}");
            let screen = section(&app, "screen");
            for want in [
                r#"<h2>Screen <span class="chip">Trail</span></h2>"#,
                r#"<li class="now"><span class="screen"><a href="/verifyRulesHold">Trail</a></span> <span class="chip">here</span>"#,
                r#"<details class="more"><summary class="dim">Status and views</summary>"#,
            ] {
                assert!(screen.contains(want), "{want}: {screen}");
            }
            let (_, app_map) = get(&player, "/verifyRulesHoldAcrossModules?tab=map");
            assert!(
                app_map.find(r#"<section id="screen">"#) < app_map.find(r#"<section id="views">"#),
                "{app_map}"
            );
        }
        let (status, page) = get(&player, &format!("/{slug}{join}tab=rules"));
        assert_eq!(status, 200, "{name}");
        let text = page_text(section(&page, "rules"));
        assert!(text.contains(rules), "{name}: {rules}: {text}");
        drop(player);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A meter for `Formal.sample` (FV15, D267 (aa), (ab)): a level from 0 to
/// 8 and a clock that ticks by 1, 2 or 3 round 7. The rules break five
/// steps deep, which a random run reaches by a longer way, ticks and all.
const METER: &str = r#"pub type t = {level: int, ticks: int}

pub type action = Up | Down | Tick(int) | Reset

pub let make = (): t => {level: 0, ticks: 0}

pub let step = (m: t, a: action): result<t, string> =>
  switch a {
  | Up => if m.level < 8 { Ok({...m, level: m.level + 1}) } else { Error("full") }
  | Down => if m.level > 0 { Ok({...m, level: m.level - 1}) } else { Error("empty") }
  | Tick(n) => Ok({...m, ticks: (m.ticks + n) % 7})
  | Reset => Ok({level: 0, ticks: 0})
  }
"#;

const METER_CHECKS: &str = r#"let actions = [Up, Down, Tick(1), Tick(2), Tick(3), Reset]

let belowFive = ("below 5", (m: t) => m.level < 5)

let noResetAtTheTop = (
  "no reset at the top",
  (m: t, a: action, _r: result<t, string>) => !(a == Reset && m.level == 5),
)

let status = (m: t) => if m.level == 0 { "Empty" } else { "Filling" }

let verifyMeter = () =>
  Formal.sample(
    ~init=make(),
    ~actions,
    ~step,
    ~always=[belowFive],
    ~moves=[noResetAtTheTop],
    ~title="Meter",
    ~status,
  )

let verifyCleanMeter = () =>
  Formal.sample(~init=make(), ~actions, ~step, ~always=[("at most 8", (m: t) => m.level <= 8)])

let testTheTraceIsShrunkAndReplays = () => {
  let report = Formal.sample(~init=make(), ~actions, ~step, ~always=[belowFive], ~moves=[noResetAtTheTop])
  let found = Formal.problems(report)->Array.map(p => (p.rule, p.kind, p.steps, p.trace))
  Test.equal(found, [
    ("below 5", Formal.Always, 5, ["Up", "Up", "Up", "Up", "Up"]),
    ("no reset at the top", Formal.Move, 6, ["Up", "Up", "Up", "Up", "Up", "Reset"]),
  ])
  // The `replay:` line, pasted.
  Test.equal(
    Formal.replay(~init=make(), ~step, ~actions=[Up, Up, Up, Up, Up]),
    Ok({level: 5, ticks: 0}),
  )
  let b = Formal.bounds(report)
  Test.equal(
    (b.complete, b.runs, b.seed, b.maxDepth, b.maxStates),
    (false, Some(1000), Some(0), None, 0),
  )
  // The same call makes the same runs.
  let again = Formal.sample(~init=make(), ~actions, ~step, ~always=[belowFive], ~moves=[noResetAtTheTop])
  Test.equal(Formal.page(again), Formal.page(report))
  Test.equal(Formal.problems(again), Formal.problems(report))
}

let testAnotherSeed = () => {
  let report = Formal.sample(~init=make(), ~actions, ~step, ~always=[belowFive], ~seed=7, ~runs=50, ~steps=20)
  Test.equal(Formal.bounds(report).seed, Some(7))
  Test.equal(Formal.problems(report)->Array.map(p => p.steps), [5])
  Test.equal(Formal.page(report)->String.includes("50 random runs of up to 20 steps (seed 7)"), true)
}

let testTheCallersMistakes = () => {
  let ran = (runs: int, steps: int) =>
    Task.isolate(() => Formal.sample(~init=make(), ~actions, ~step, ~runs, ~steps))
    ->Result.map(_ => ())
    ->Result.mapError(p => p.message)
  Test.equal(
    ran(0, 50),
    Error("Formal.sample: ~runs is 0: pass ~runs=1 or more, how many random runs to make (1000 when left out)"),
  )
  Test.equal(
    ran(10, -1),
    Error("Formal.sample: ~steps is -1: pass ~steps=1 or more, how many steps each run may take (50 when left out)"),
  )
  Test.equal(ran(1, 1), Ok())
}

// A panic is shrunk too: the same call, with the same message.
let verifyPanickyMeter = () =>
  Formal.sample(
    ~init=make(),
    ~actions,
    ~step=(m, a) => if m.level == 3 && a == Down { panic("stuck at 3") } else { step(m, a) },
    ~within=(m: t) => m.level < 7,
  )
"#;

#[test]
fn formal_sample_finds_a_deep_bug_with_a_short_trace() {
    // FV15, D267 (aa), (ab): random runs from a fixed seed, the same rules,
    // each problem's trace shrunk, and the same report as `verify`.
    let dir = package(
        "formal-sample",
        &[
            ("src/main.hex", MAIN),
            ("src/meter.hex", METER),
            ("src/meter.test.hex", METER_CHECKS),
        ],
    );
    // The model checks with problems fail `hex test`; the tests pass.
    let all = hex_test(&dir);
    assert_eq!(all.stderr, "");
    assert_eq!(all.status, 1, "{}", all.stdout);
    assert!(
        all.stdout
            .ends_with("FAIL  formal-sample  2 of 6 tests failed  <t>\n"),
        "{}",
        all.stdout
    );
    // The problems, shrunk to five steps, and the same text each time.
    let meter = hex_test_with(&dir, &["-run", "verifyMeter"]);
    assert_eq!(meter.status, 1, "{}", meter.stdout);
    insta::assert_snapshot!("sample_meter", meter.stdout);
    assert_eq!(
        hex_test_with(&dir, &["-run", "verifyMeter"]).stdout,
        meter.stdout
    );
    let panicky = hex_test_with(&dir, &["-run", "verifyPanickyMeter"]);
    assert_eq!(panicky.stderr, "");
    assert_eq!(panicky.status, 1, "{}", panicky.stdout);
    insta::assert_snapshot!("sample_panicky_meter", panicky.stdout);
    // A model with no problem: how far the runs went, never "every
    // reachable state".
    let clean = hex_test_with(&dir, &["-run", "verifyCleanMeter"]);
    assert_eq!(clean.status, 0, "{}", clean.stdout);
    assert_eq!(
        clean.stdout,
        "Formal.sample checked 1000 random runs of up to 50 steps (seed 0), 63 states \
         and 378 steps: 1 rule holds in them\n\
         ok    formal-sample  1 test  <t>\n",
    );
    // Built with LLVM, the same runs and the same text.
    if cfg!(feature = "llvm") {
        for check in ["verifyMeter", "verifyPanickyMeter", "verifyCleanMeter"] {
            let debug = hex_test_with(&dir, &["-run", check]);
            let release = hex_test_with(&dir, &["-release", "-run", check]);
            assert_eq!(release.stdout, debug.stdout, "{check}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hex_verify_writes_and_plays_a_sample() {
    // D267 (aa): `hex verify`, `--json` and `--play` read a sample's report
    // as they read any report; it says it is a sample.
    let dir = package(
        "formal-sample-verify",
        &[
            ("src/main.hex", MAIN),
            ("src/meter.hex", METER),
            ("src/meter.test.hex", METER_CHECKS),
        ],
    );
    let pages = hex_verify(&dir, &[]);
    assert_eq!(pages.status, 1, "{}", pages.stderr);
    assert!(
        !pages.stdout.contains("every reachable"),
        "{}",
        pages.stdout
    );
    assert!(!pages.stdout.contains("verified"), "{}", pages.stdout);
    insta::assert_snapshot!("sample_verify_pages", pages.stdout);
    let json = hex_verify(&dir, &["--json"]);
    assert_eq!(json.status, 1, "{}", json.stderr);
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let meter = &value["checks"][0];
    assert_eq!(meter["function"], "verifyMeter");
    assert_eq!(meter["bounds"]["runs"], 1000);
    assert_eq!(meter["bounds"]["seed"], 0);
    assert_eq!(meter["bounds"]["complete"], false);
    insta::assert_snapshot!(
        "sample_verify_json",
        serde_json::to_string_pretty(meter).unwrap()
    );
    // The player lists the sample and plays the shrunk trace of each
    // problem: `Up` is position 0 of `~actions`, `Reset` 5.
    let player = play(&dir, &[]);
    let (status, list) = get(&player, "/");
    assert_eq!(status, 200);
    assert!(
        list.contains(r#"<a class="chip bad" href="/verifyMeter?tab=problems">2 problems</a>"#),
        "{list}"
    );
    assert!(
        list.contains(r#"<p class="dim">1000 random runs of up to 50 steps (seed 0), "#),
        "{list}"
    );
    let (_, start) = get(&player, "/verifyMeter?tab=problems");
    assert!(
        page_text(&start).contains(
            "Meter 2 problems a sample of 1000 runs About this check Meter · verifyMeter Formal.sample checked 1000 random runs of up to 50 steps (seed 0)"
        ),
        "{start}"
    );
    let problems = section(&start, "problems");
    for link in [
        r#"<a href="/verifyMeter?t=0.0.0.0.0">play it</a>"#,
        r#"<a href="/verifyMeter?t=0.0.0.0.0.5">play it</a>"#,
    ] {
        assert!(problems.contains(link), "{link}: {problems}");
    }
    let (status, broken) = get(&player, "/verifyMeter?t=0.0.0.0.0");
    assert_eq!(status, 200);
    let text = page_text(&broken);
    assert!(text.contains("Broken here: below 5"), "{text}");
    assert!(
        text.contains("This is the trace of rule \"below 5\"."),
        "{text}"
    );
    let (_, reset) = get(&player, "/verifyMeter?t=0.0.0.0.0.5");
    let text = page_text(&reset);
    assert!(text.contains("Broken here: no reset at the top"), "{text}");
    drop(player);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A door that opens, shuts, locks and unlocks, for `Formal.follow`.
const LOCK: &str = r#"pub type t = {shut: bool, locked: bool}

pub type action = Open | Close | Lock | Unlock

pub type error =
  | Locked
  | NotShut
  | AlreadyOpen
  | AlreadyShut
  | NotLocked
  | AlreadyLocked

pub let make = (): t => {shut: true, locked: false}

pub let step = (d: t, a: action): result<t, error> =>
  switch a {
  | Open if d.locked => Error(Locked)
  | Open if !d.shut => Error(AlreadyOpen)
  | Open => Ok({...d, shut: false})
  | Close if d.shut => Error(AlreadyShut)
  | Close => Ok({...d, shut: true})
  | Lock if !d.shut => Error(NotShut)
  | Lock if d.locked => Error(AlreadyLocked)
  | Lock => Ok({...d, locked: true})
  | Unlock if !d.locked => Error(NotLocked)
  | Unlock => Ok({...d, locked: false})
  }
"#;

/// The door in a `Shared` cell as a system, with a bug or none, followed
/// with `Formal.follow` (D267 (af)).
const LOCK_FOLLOW: &str = r#"// A door in a `Shared` cell as the system: each action is a door of its
// own, which answers and saves. `bug` names what the system does wrong.
type bug = NoBug | LocksOpenDoors | ForgetsUnlocking | NoUnlockDoor

type seen = {answer: string, saved: t}

let doorOf = (bug: bug, a: action): option<(t, action) => result<t, error>> =>
  switch (bug, a) {
  | (NoUnlockDoor, Unlock) => None
  | (LocksOpenDoors, Lock) =>
    Some(
      (d, _) =>
        if d.locked { Error(AlreadyLocked) } else { Ok({...d, locked: true}) },
    )
  | (ForgetsUnlocking, Unlock) => Some((d, a) => step(d, a)->Result.map(_ => d))
  | _ => Some(step)
  }

let sendWith = (bug: bug) =>
  (cell: Shared.t<t>, a: action): option<seen> =>
    doorOf(bug, a)->Option.map(door => {
      let answer = switch door(Shared.get(cell), a) {
      | Ok(after) => {
        let _ = cell->Shared.update(_ => after)
        "ok"
      }
      | Error(e) => `${e}`
      }
      {answer, saved: Shared.get(cell)}
    })

let expect = (before: t, _a: action, after: result<t, error>): seen =>
  switch after {
  | Ok(d) => {answer: "ok", saved: d}
  | Error(e) => {answer: `${e}`, saved: before}
  }

let start = () => Shared.make(make())

let actions = [Open, Close, Lock, Unlock]

let status = (d: t) =>
  if d.locked { "Locked" } else if d.shut { "Shut" } else { "Open" }

let follow = (bug: bug) => {
  let report = Formal.verify(~init=make(), ~actions, ~step, ~status)
  Formal.follow(report, ~start, ~send=sendWith(bug), ~expect)
}

// What a test checks of each difference.
let short = (ds: array<Formal.difference>) =>
  ds->Array.map(d => (d.steps, d.trace, d.probe, d.action, d.system))

let testTheDoorDoesWhatTheModelSays = () => {
  Test.equal(follow(NoBug)->Array.length, 0)
  // A report that is not complete says so.
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~neverAccepted=["Close", "Unlock"],
    ~step,
    ~status,
    ~maxDepth=1,
  )
  let found = Formal.follow(report, ~start, ~send=sendWith(NoBug), ~expect)
  Test.equal(found->Array.length, 0)
}

let lockedOpen = Some("{answer: \"ok\", saved: {shut: false, locked: true}}")

let testOnlyAProbeFindsALockOnAnOpenDoor = () =>
  Test.equal(
    short(follow(LocksOpenDoors)),
    [(1, ["Open"], true, "Lock", lockedOpen)],
  )

let testAWrongStateSaved = () => {
  let found = follow(ForgetsUnlocking)
  let trace = ["Open", "Close", "Lock"]
  let saved = Some("{answer: \"ok\", saved: {shut: true, locked: true}}")
  Test.equal(short(found), [(3, trace, false, "Unlock", saved)])
  Test.equal(
    found->Array.map(d => d.model),
    ["{answer: \"ok\", saved: {shut: true, locked: false}}"],
  )
}

let testNoDoorForAnActionTheModelAccepts = () => {
  let trace = ["Open", "Close", "Lock"]
  Test.equal(short(follow(NoUnlockDoor)), [(3, trace, false, "Unlock", None)])
}

let testEveryViewAtOnce = () => {
  let report = Formal.verify(
    ~init=make(),
    ~actions,
    ~step,
    ~views=[
      ("lock", d => if d.locked { "Locked" } else { "Unlocked" }),
      ("leaf", d => if d.shut { "Shut" } else { "Open" }),
    ],
  )
  let found = Formal.follow(
    report,
    ~start,
    ~send=sendWith(LocksOpenDoors),
    ~expect,
  )
  Test.equal(short(found), [(1, ["Open"], true, "Lock", lockedOpen)])
}

let testNeitherStatusNorViews = () => {
  let report = Formal.verify(~init=make(), ~actions, ~step)
  let _ = Formal.follow(report, ~start, ~send=sendWith(NoBug), ~expect)
}
"#;

#[test]
fn formal_follow_finds_where_a_system_differs_from_its_model() {
    // D267 (af): `Formal.follow` sends the sequences of `paths` to a
    // system, probes each state with the actions the model rejects there,
    // and prints one line and the shortest differences.
    let dir = package(
        "formal-follow",
        &[
            ("src/main.hex", MAIN),
            ("src/lock.hex", LOCK),
            ("src/lock.test.hex", LOCK_FOLLOW),
        ],
    );
    // The tests pass and print what `follow` found: `-v` shows it (FV33).
    let run = |test: &str| hex_test_with(&dir, &["-v", "-run", test]);
    // A system that does what the model says; a report that is not
    // complete says so.
    let follows = run("testTheDoorDoesWhatTheModelSays");
    assert_eq!(follows.stderr, "");
    assert_eq!(follows.status, 0, "{}", follows.stdout);
    insta::assert_snapshot!("follow_no_bug", follows.stdout);
    // Locking an open door: no sequence sends it, only a probe does.
    let probe = run("testOnlyAProbeFindsALockOnAnOpenDoor");
    assert_eq!(probe.status, 0, "{}", probe.stdout);
    insta::assert_snapshot!("follow_probe", probe.stdout);
    // An unlock that answers "ok" but saves nothing.
    let saved = run("testAWrongStateSaved");
    assert_eq!(saved.status, 0, "{}", saved.stdout);
    insta::assert_snapshot!("follow_wrong_state", saved.stdout);
    // No door for an action the model accepts.
    let door = run("testNoDoorForAnActionTheModelAccepts");
    assert_eq!(door.status, 0, "{}", door.stdout);
    insta::assert_snapshot!("follow_no_door", door.stdout);
    // Views and no status: every view at once.
    let views = run("testEveryViewAtOnce");
    assert_eq!(views.status, 0, "{}", views.stdout);
    insta::assert_snapshot!("follow_views", views.stdout);
    // Neither: a panic that says what to pass.
    let neither = run("testNeitherStatusNorViews");
    assert_eq!(neither.status, 1, "{}", neither.stdout);
    insta::assert_snapshot!("follow_neither", neither.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Three interchangeable ids, each opened with a fresh ticket and closed
/// again, for `~symmetry` (D267 (al)): `key` renames them in the order of
/// their tickets; `keyRenumbers` also renumbers the tickets, which merges
/// states a rule on tickets tells apart; `stepNamesA` lets only `A` grab.
const IDS: &str = r#"// Three interchangeable ids, each opened with a fresh ticket and closed
// again, and a token one held id may grab.
pub type id = A | B | C

pub type t = {held: Map.t<id, int>, token: option<id>, next: int}

pub type action = Open(id) | Close(id) | Grab(id)

pub type error = AlreadyOpen(id) | NotOpen(id) | Taken

pub let ids = [A, B, C]

pub let init: t = {held: Map.make(), token: None, next: 1}

pub let actions: array<action> =
  ids
  ->Array.map(i => Open(i))
  ->Array.concat(ids->Array.map(i => Close(i)))
  ->Array.concat(ids->Array.map(i => Grab(i)))

pub let step = (s: t, a: action): result<t, error> =>
  switch a {
  | Open(i) =>
    if s.held->Map.has(i) {
      Error(AlreadyOpen(i))
    } else {
      let mut h = s.held
      h->Map.set(i, s.next)
      Ok({...s, held: h, next: s.next + 1})
    }
  | Close(i) =>
    if s.held->Map.has(i) {
      let mut h = s.held
      let _ = h->Map.delete(i)
      let token = if s.token == Some(i) { None } else { s.token }
      Ok({...s, held: h, token})
    } else {
      Error(NotOpen(i))
    }
  | Grab(i) =>
    if !s.held->Map.has(i) {
      Error(NotOpen(i))
    } else if s.token != None {
      Error(Taken)
    } else {
      Ok({...s, token: Some(i)})
    }
  }

// Only A may take the token: a model that names one id.
pub let stepNamesA = (s: t, a: action): result<t, error> =>
  switch a {
  | Grab(i) if i != A => Error(Taken)
  | _ => step(s, a)
  }

pub let within = (s: t): bool => s.next <= 5

let tickets = (s: t): array<int> =>
  s.held->Map.values->Array.toSorted((x, y) => compare(x, y))

pub let pairTwoThree = (s: t): bool => tickets(s) == [2, 3]

pub let tokenOnTwo = (s: t): bool =>
  tickets(s) == [2, 3]
    && switch s.token {
    | Some(i) => s.held->Map.get(i) == Some(2)
    | None => false
    }

pub let tokenHeld = (s: t): bool =>
  switch s.token {
  | Some(i) => s.held->Map.has(i)
  | None => true
  }

pub let ticketsAtMostThree = (s: t): bool =>
  tickets(s)->Array.every(v => v <= 3)

let signature = (s: t, i: id): (int, int) =>
  switch s.held->Map.get(i) {
  | Some(v) => (0, v)
  | None => (1, 0)
  }

let renamed = (s: t, order: array<id>): t => {
  let rename = (x: id): id =>
    switch order->Array.indexOf(x) {
    | Some(k) => ids->Array.unsafeGet(k)
    | None => x
    }
  let entries = s.held->Map.entries->Array.map(((k, v)) => (rename(k), v))
  {...s, held: Map.fromEntries(entries), token: s.token->Option.map(rename)}
}

// The key: ids renamed in the order of their tickets, free ones last.
pub let key = (s: t): t => {
  let order = ids->Array.toSorted((x, y) => compare(signature(s, x), signature(s, y)))
  if order == ids { s } else { renamed(s, order) }
}

// A wrong key: it also renumbers the tickets 1, 2, ... in their order,
// so it merges states that the rule on tickets 2 and 3 tells apart.
pub let keyRenumbers = (s: t): t => {
  let k = key(s)
  let order = tickets(k)
  let rank = (v: int): int => order->Array.indexOf(v)->Option.getOr(0) + 1
  let entries = k.held->Map.entries->Array.map(((i, v)) => (i, rank(v)))
  {...k, held: Map.fromEntries(entries)}
}
"#;

/// The checks of `~symmetry` on the ids.
const IDS_CHECKS: &str = r#"let rules = [
  ("never tickets 2 and 3", (s: t) => !pairTwoThree(s)),
  ("never the token on ticket 2 beside 3", (s: t) => !tokenOnTwo(s)),
  ("no ticket above 3", ticketsAtMostThree),
  ("token on a held id", tokenHeld),
]

let allClosed = ("all can be closed", (s: t) => s.held->Map.size == 0)

let status = (s: t) => `held${s.held->Map.size}`

let checkWith = (symmetry: option<t => t>) =>
  switch symmetry {
  | Some(f) =>
    Formal.verify(
      ~init,
      ~actions,
      ~step,
      ~always=rules,
      ~alwaysReach=[allClosed],
      ~within,
      ~symmetry=f,
      ~status,
    )
  | None =>
    Formal.verify(
      ~init,
      ~actions,
      ~step,
      ~always=rules,
      ~alwaysReach=[allClosed],
      ~within,
      ~status,
    )
  }

let actionOf = (text: string): action =>
  switch actions->Array.find(a => `${a}` == text) {
  | Some(a) => a
  | None => panic(`no action ${text}`)
  }

let ruleOf = (name: string): (t => bool) =>
  switch rules->Array.find(((n, _)) => n == name) {
  | Some((_, rule)) => rule
  | None => panic(`no rule ${name}`)
  }

let testFewerStatesTheSameRulesAndRealTraces = () => {
  let plain = checkWith(None)
  let sym = checkWith(Some(key))
  Test.equal((Formal.bounds(plain).states, Formal.bounds(sym).states), (500, 98))
  Test.equal(
    (Formal.bounds(plain).symmetry, Formal.bounds(sym).symmetry),
    (false, true),
  )
  let named = (r: Formal.report<t, action, error>) =>
    Formal.problems(r)->Array.map(p => (p.rule, p.kind))
  Test.equal(named(sym), named(plain))
  Test.equal(named(sym)->Array.length, 3)
  // Every trace is a run of `step` alone, which ends where its rule is
  // broken.
  for p in Formal.problems(sym) {
    let acts = p.trace->Array.map(actionOf)
    switch Formal.replay(~init, ~step, ~actions=acts) {
    | Ok(s) => {
      Test.equal(ruleOf(p.rule)(s), false)
      Test.equal(`${s}`, p.state)
    }
    | Error(e) => Test.fatal(`${p.rule}: step ${e.at} rejected with ${e.error}`)
    }
  }
}

let testPathsAndFollowAreRunsOfStep = () => {
  let sym = checkWith(Some(key))
  let sequences = Formal.paths(sym)
  Test.equal(sequences->Array.length > 0, true)
  for actions in sequences {
    switch Formal.replay(~init, ~step, ~actions) {
    | Ok(_) => ()
    | Error(e) => Test.fatal(`${actions}: step ${e.at} rejected with ${e.error}`)
    }
  }
  // A system that is exactly `step`.
  let start = () => Shared.make(init)
  let send = (system: Shared.t<t>, a: action): option<string> =>
    switch step(Shared.get(system), a) {
    | Ok(next) => {
      let _ = system->Shared.update(_ => next)
      Some(`ok ${next}`)
    }
    | Error(e) => Some(`error ${e}`)
    }
  let expect = (_: t, _: action, after: result<t, error>): string =>
    switch after {
    | Ok(s) => `ok ${s}`
    | Error(e) => `error ${e}`
    }
  Test.equal(Formal.follow(sym, ~start, ~send, ~expect), [])
}

// The rule on tickets 1 and 3 is broken only in states that the wrong key
// gives the key of a state where it holds, found first.
let oneAndThree = (
  "never tickets 1 and 3",
  (s: t) => s.held->Map.values->Array.toSorted((x, y) => compare(x, y)) != [1, 3],
)

let testAWrongKeyIsAProblem = () => {
  let wrong = Formal.verify(
    ~init,
    ~actions,
    ~step,
    ~always=[oneAndThree],
    ~within,
    ~symmetry=keyRenumbers,
  )
  let found = Formal.problems(wrong)->Array.map(p => (p.rule, p.kind, p.trace))
  let trace = ["Open(A)", "Open(B)", "Open(C)", "Close(B)"]
  Test.equal(found, [("~symmetry", Formal.Symmetry, trace)])
  // The right key finds the rule broken, with the same trace.
  let right = Formal.verify(
    ~init,
    ~actions,
    ~step,
    ~always=[oneAndThree],
    ~within,
    ~symmetry=key,
  )
  let found = Formal.problems(right)->Array.map(p => (p.rule, p.kind, p.trace))
  Test.equal(found, [("never tickets 1 and 3", Formal.Always, trace)])
}

let testAStepThatNamesAnIdIsAProblem = () => {
  let report = Formal.verify(
    ~init,
    ~actions,
    ~step=stepNamesA,
    ~always=[("token on a held id", tokenHeld)],
    ~within,
    ~symmetry=key,
    ~status,
  )
  let found = Formal.problems(report)->Array.map(p => (p.rule, p.kind, p.trace))
  Test.equal(found, [("~symmetry", Formal.Symmetry, ["Open(B)"])])
}

// A model check that holds, for `hex verify`.
let verifyTheToken = () =>
  Formal.verify(
    ~init,
    ~actions,
    ~step,
    ~always=[("token on a held id", tokenHeld)],
    ~within,
    ~maxDepth=3,
    ~symmetry=key,
    ~status,
    ~title="Ids",
  )
"#;

#[test]
fn formal_symmetry_explores_one_state_per_key() {
    // D267 (al): `~symmetry` gives a state its key; the first state found
    // with a key stands for it, so every trace, sequence and step followed
    // is a run of `step`, and a wrong key is a problem.
    let dir = package(
        "formal-symmetry",
        &[
            ("src/main.hex", MAIN),
            ("src/ids.hex", IDS),
            ("src/ids.test.hex", IDS_CHECKS),
        ],
    );
    let run = |test: &str| hex_test_with(&dir, &["-run", test]);
    let fewer = run("testFewerStatesTheSameRulesAndRealTraces");
    assert_eq!(fewer.stderr, "");
    assert_eq!(fewer.status, 0, "{}", fewer.stdout);
    // The summary line says how far the run went, up to `~symmetry`.
    let summaries: Vec<&str> = fewer
        .stdout
        .lines()
        .filter(|line| line.starts_with("Formal.verify"))
        .collect();
    insta::assert_snapshot!("symmetry_summary", summaries.join("\n"));
    let paths = run("testPathsAndFollowAreRunsOfStep");
    assert_eq!(paths.status, 0, "{}", paths.stdout);
    assert!(
        paths
            .stdout
            .contains(": the system did what the model says\n"),
        "{}",
        paths.stdout
    );
    // These pass and print the problems they look at: `-v` shows them.
    let wrong = hex_test_with(&dir, &["-v", "-run", "testAWrongKeyIsAProblem"]);
    assert_eq!(wrong.status, 0, "{}", wrong.stdout);
    insta::assert_snapshot!("symmetry_wrong_key", wrong.stdout);
    let names = hex_test_with(&dir, &["-v", "-run", "testAStepThatNamesAnIdIsAProblem"]);
    assert_eq!(names.status, 0, "{}", names.stdout);
    insta::assert_snapshot!("symmetry_step_names_an_id", names.stdout);
    // `hex verify --json` says so in the bounds, and the player in its chip.
    let json = hex_verify(&dir, &["--json"]);
    assert_eq!(json.status, 0, "{}", json.stderr);
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let check = &value["checks"][0];
    assert_eq!(check["function"], "verifyTheToken");
    assert_eq!(check["bounds"]["symmetry"], true);
    assert_eq!(
        check["summary"],
        "Formal.verify checked every state up to 3 steps, up to ~symmetry, \
         10 states and 45 steps: 1 rule holds, no witnesses"
    );
    let player = play(&dir, &[]);
    let (status, page) = get(&player, "/verifyTheToken");
    assert_eq!(status, 200);
    assert!(page.contains(">up to 3 steps and ~symmetry<"), "{page}");
    drop(player);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The checks of the ids with the key `Formal.symmetric` makes from their
/// values (D267 (am)), beside the key written by hand.
const IDS_SYMMETRIC: &str = r#"
let derived: t => t = Formal.symmetric([Symmetry.ids(ids)])

let testTheDerivedKeyGivesTheStatesOfTheKeyByHand = () => {
  let byHand = checkWith(Some(key))
  let sym = checkWith(Some(derived))
  Test.equal(Formal.bounds(sym).states, 98)
  Test.equal(
    (Formal.bounds(sym).states, Formal.bounds(sym).steps),
    (Formal.bounds(byHand).states, Formal.bounds(byHand).steps),
  )
  let named = (r: Formal.report<t, action, error>) =>
    Formal.problems(r)->Array.map(p => (p.rule, p.kind, p.steps))
  Test.equal(named(sym), named(byHand))
  Test.equal(named(sym)->Array.length, 3)
  // Every trace is a run of `step` alone, which ends where its rule is
  // broken.
  for p in Formal.problems(sym) {
    let acts = p.trace->Array.map(actionOf)
    switch Formal.replay(~init, ~step, ~actions=acts) {
    | Ok(s) => {
      Test.equal(ruleOf(p.rule)(s), false)
      Test.equal(`${s}`, p.state)
    }
    | Error(e) => Test.fatal(`${p.rule}: step ${e.at} rejected with ${e.error}`)
    }
  }
  for actions in Formal.paths(sym) {
    switch Formal.replay(~init, ~step, ~actions) {
    | Ok(_) => ()
    | Error(e) => Test.fatal(`${actions}: step ${e.at} rejected with ${e.error}`)
    }
  }
}

let verifyTheTokenByHand = () =>
  Formal.verify(
    ~init,
    ~actions,
    ~step,
    ~always=rules,
    ~within,
    ~symmetry=key,
    ~status,
  )

let verifyTheTokenDerived = () =>
  Formal.verify(
    ~init,
    ~actions,
    ~step,
    ~always=rules,
    ~within,
    ~symmetry=derived,
    ~status,
  )
"#;

#[test]
fn formal_symmetric_gives_the_states_of_the_key_by_hand() {
    // FV16b, D267 (am): `Formal.symmetric([Symmetry.ids(ids)])` in place of
    // the key written by hand, with `@deriving(Symmetry)` on the types of
    // the state: the same states and steps, the same rules broken with the
    // same traces, each a run of `step` alone, and the same report.
    let ids = IDS
        .replace(
            "pub type id = A | B | C",
            "@deriving(Symmetry)\npub type id = A | B | C",
        )
        .replace("pub type t = {", "@deriving(Symmetry)\npub type t = {");
    let tests = format!("{IDS_CHECKS}{IDS_SYMMETRIC}");
    let dir = package(
        "formal-symmetric",
        &[
            ("src/main.hex", MAIN),
            ("src/ids.hex", &ids),
            ("src/ids.test.hex", &tests),
        ],
    );
    let run = |test: &str| hex_test_with(&dir, &["-run", test]);
    let same = run("testTheDerivedKeyGivesTheStatesOfTheKeyByHand");
    assert_eq!(same.stderr, "");
    assert_eq!(same.status, 0, "{}", same.stdout);
    let by_hand = run("verifyTheTokenByHand");
    let derived = run("verifyTheTokenDerived");
    assert_eq!(derived.stderr, "");
    assert_eq!(derived.status, 1, "{}", derived.stdout);
    assert_eq!(by_hand.status, 1, "{}", by_hand.stdout);
    // The report is the same; only the name and line of the test differ.
    let report = |stdout: &str| stdout.split("--- FAIL").next().unwrap_or("").to_string();
    assert_eq!(report(&derived.stdout), report(&by_hand.stdout));
    assert!(
        derived.stdout.starts_with(
            "Formal.verify checked every reachable state within ~within up to ~symmetry, \
             98 states and 639 steps"
        ),
        "{}",
        derived.stdout
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A model's world in `app.test.hex`, for the gate in `routes.test.hex`.
const APP_TESTS: &str = "pub type state = Idle | Busy\n\
     pub let actions = [Idle, Busy]\n\
     let testActions = () => Test.equal(Array.length(actions), 2)\n";

/// The gate: another test file names the world by its module's name.
const ROUTE_TESTS: &str = "let testGate = () => {\n\
     \x20 let first: App.state = App.Idle\n\
     \x20 Test.equal(Array.length(App.actions), if first == App.Busy { 0 } else { 2 })\n\
     }\n";

#[test]
fn a_test_files_pub_items_are_for_other_test_files_alone() {
    // D267 (ad): `routes.test.hex` names the `pub` items of
    // `app.test.hex` as `App.actions`, `App.state` and `App.Idle`.
    let files = [
        ("src/main.hex", MAIN),
        ("src/app.hex", "pub let start = 0\n"),
        ("src/app.test.hex", APP_TESTS),
        ("src/routes.hex", "pub let root = \"/\"\n"),
        ("src/routes.test.hex", ROUTE_TESTS),
    ];
    let dir = package("test-items", &files);
    let run = hex_test(&dir);
    assert_eq!(run.stderr, "");
    assert_eq!(run.status, 0, "{}", run.stdout);
    assert_eq!(run.stdout, "ok    test-items  2 tests  <t>\n");
    // An ordinary file may not, under `hex test` too: a build has no test
    // files to find them in.
    let routes = "pub let count = Array.length(App.actions)\n\
         pub let idle = (s: App.state) => s == App.Idle\n";
    std::fs::write(dir.join("src/routes.hex"), routes).unwrap();
    let run = hex_test(&dir);
    assert_eq!(run.status, 1, "{}", run.stdout);
    insta::assert_snapshot!("test_items_outside_tests", run.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Three counters whose levels are wide, and whose states cost enough
/// (`busy`), for `Formal.verify` to check most levels on several tasks
/// (FV16c): rules broken and witnesses met inside such a level, a
/// `~maxStates` stop inside one, a wrong key of `~symmetry`, and a panic
/// in `step` on a worker task.
const CUBE: &str = r#"
// Three counters up to 10: levels of up to 91 states, wide enough for
// `Formal.verify` to check them on several tasks.
pub type t = {x: int, y: int, z: int}

pub type action = IncX | IncY | IncZ

pub let top = 10

pub let init: t = {x: 0, y: 0, z: 0}

pub let actions = [IncX, IncY, IncZ]

pub let step = (s: t, a: action): result<t, string> =>
  switch a {
  | IncX => if s.x < top { Ok({...s, x: s.x + 1}) } else { Error("x is full") }
  | IncY => if s.y < top { Ok({...s, y: s.y + 1}) } else { Error("y is full") }
  | IncZ => if s.z < top { Ok({...s, z: s.z + 1}) } else { Error("z is full") }
  }

// Work enough for a state to cost a level more than handing it out.
pub let busy = (s: t): bool => {
  let mut h = s.x + s.y + s.z
  for k in 0 to 100000 { h = (h * 31 + k) % 1000003 }
  h >= 0
}
"#;

const CUBE_CHECKS: &str = r#"
let always = [
  ("busy", busy),
  ("x and y stay below 15", (s: t) => s.x + s.y < 15),
]

let moves = [
  ("z reaches 8 only with x not 5", (_s: t, a: action, r: result<t, string>) =>
    switch (a, r) {
    | (IncZ, Ok(n)) => !(n.z == 8 && n.x == 5)
    | _ => true
    }),
]

let reach = [
  ("x and y are 7", (s: t) => s.x == 7 && s.y == 7),
  ("x is past the top", (s: t) => s.x > top),
]

let reachMove = [("y reaches 9", (_s: t, a: action, r: result<t, string>) =>
  switch (a, r) {
  | (IncY, Ok(n)) => n.y == 9
  | _ => false
  })]

let status = (s: t) => if s.x > s.y { "x ahead" } else { "y ahead" }

let verifyCubeRules = () =>
  Formal.verify(
    ~init,
    ~actions,
    ~step,
    ~always,
    ~moves,
    ~reach,
    ~reachMove,
    ~status,
  )

let verifyCubeStopped = () =>
  Formal.verify(
    ~init,
    ~actions,
    ~step,
    ~always,
    ~moves,
    ~reach,
    ~reachMove,
    ~maxStates=600,
  )

// Wrong: x and y are told apart by `status`.
let swapped = (s: t): t =>
  if s.x >= 5 && s.y >= 5 && s.y < s.x { {...s, x: s.y, y: s.x} } else { s }

let verifyCubeSwapped = () =>
  Formal.verify(
    ~init,
    ~actions,
    ~step,
    ~always,
    ~moves,
    ~reach,
    ~reachMove,
    ~symmetry=swapped,
    ~status,
  )

let verifyCubePanics = () =>
  Formal.verify(
    ~init,
    ~actions,
    ~step=(s, a) =>
      if s.x == 4 && s.y == 6 && s.z == 3 && a == IncZ {
        panic("boom")
      } else {
        step(s, a)
      },
    ~always,
    ~reach,
  )

// The four, one after the other, so that what they print comes in order.
let testTheFourInOrder = () => {
  let found = [
    verifyCubeRules(),
    verifyCubeStopped(),
    verifyCubeSwapped(),
    verifyCubePanics(),
  ]->Array.map(r => Formal.problems(r)->Array.length)
  Test.equal(found, [3, 3, 4, 3])
}
"#;

/// `hex <args>` in the package `dir` on `workers` worker threads, with the
/// time on the package's line written `<t>`, as `hex_test_with` does.
fn hex_on_workers(dir: &Path, args: &[&str], workers: &str) -> Run {
    runtime();
    let output = Command::new(env!("CARGO_BIN_EXE_hex"))
        .args(args)
        .current_dir(dir)
        .env("HEX_LEAK_CHECK", "1")
        .env("HEX_WORKERS", workers)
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

#[test]
fn formal_verify_reports_the_same_on_any_number_of_tasks() {
    // FV16c: the fast pass checks a wide level in batches on several tasks
    // and merges them in order, so what `verify` prints and what `hex
    // verify --json` writes are the same, byte for byte, whatever
    // `HEX_WORKERS` is.
    let dir = package(
        "formal-wide",
        &[
            ("src/main.hex", MAIN),
            ("src/cube.hex", CUBE),
            ("src/cube.test.hex", CUBE_CHECKS),
        ],
    );
    // One test runs the four model checks in order: `hex test` runs tests
    // at the same time, and would print their reports in any order.
    // The test passes, so `-v` shows what they printed (FV33).
    let test = ["test", "-v", "-run", "testTheFourInOrder"];
    let one = hex_on_workers(&dir, &test, "1");
    assert_eq!(one.status, 0, "{}", one.stdout);
    assert_eq!(one.stderr, "");
    for says in [
        "rule \"x and y stay below 15\" is broken after 15 steps",
        "stopped at ~maxStates=600 states",
        "~symmetry gives one key to states that ~status tells apart",
        "step panicked after 14 steps: boom",
    ] {
        assert!(one.stdout.contains(says), "{}", one.stdout);
    }
    // Under 4 threads `verify` stays on one task; 4 and 8 share a level.
    for workers in ["2", "4", "8"] {
        let many = hex_on_workers(&dir, &test, workers);
        assert_eq!(many.status, one.status, "on {workers}");
        assert_eq!(many.stderr, one.stderr, "on {workers}");
        assert_eq!(many.stdout, one.stdout, "on {workers}");
    }
    let one = hex_on_workers(&dir, &["verify", "--json"], "1");
    assert_eq!(one.status, 1, "{}", one.stderr);
    let value: serde_json::Value = serde_json::from_str(&one.stdout).unwrap();
    assert_eq!(value["checks"].as_array().map(Vec::len), Some(4));
    for workers in ["4", "8"] {
        let many = hex_on_workers(&dir, &["verify", "--json"], workers);
        assert_eq!(many.status, one.status, "--json on {workers}");
        assert_eq!(many.stderr, one.stderr, "--json on {workers}");
        assert_eq!(many.stdout, one.stdout, "--json on {workers}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A shop whose status, action and error types have doc comments on their
/// constructors (D267 (aq)): one of each has none, one has two paragraphs,
/// and two have text that HTML and a Markdown table would read.
const SHOP_DOCS: &str = r#"@deriving(Doc)
pub type status =
  /** Nothing is paid yet; the <cart> can | still change. */
  | Cart
  /**
  The order is paid
  and waits.

  This second paragraph is not shown.
  */
  | Paid
  | Gone

@deriving(Doc)
pub type action =
  /** Pay for the order. */
  | Pay
  /** Throw it away. */
  | Drop(int)
  | Wait

@deriving(Doc)
pub type error =
  /** It was paid already. */
  | AlreadyPaid
  /** The order is <gone> | lost. */
  | Missing
  | Busy

pub let step = (s: status, a: action): result<status, error> =>
  switch (s, a) {
  | (Cart, Pay) => Ok(Paid)
  | (Paid, Pay) => Error(AlreadyPaid)
  | (Cart | Paid, Drop(_)) => Ok(Gone)
  | (Cart | Paid, Wait) => Error(Busy)
  | (Gone, _) => Error(Missing)
  }
"#;

/// The shop checked with the three doc functions, with only `~actionDoc`
/// (which gives nothing for `Drop(1)`, so `Drop(2)` gives the meaning),
/// with views only, and as a sample.
const SHOP_DOCS_CHECKS: &str = r###"
let actions = [Pay, Drop(1), Drop(2), Wait]

let shown = (s: status) => `${s}`

let verifyShop = () =>
  Formal.verify(
    ~init=Cart,
    ~actions,
    ~neverAccepted=["Wait"],
    ~step,
    ~title="Shop",
    ~status=shown,
    ~statusDoc=Doc.of,
    ~actionDoc=Doc.of,
    ~errorDoc=Doc.of,
  )

let verifyActionsOnly = () =>
  Formal.verify(
    ~init=Cart,
    ~actions,
    ~neverAccepted=["Wait"],
    ~step,
    ~title="Actions only",
    ~status=shown,
    ~actionDoc=(a: action) =>
      switch a {
      | Drop(1) => None
      | _ => Doc.of(a)
      },
  )

let verifyViewsOnly = () =>
  Formal.verify(
    ~init=Cart,
    ~actions,
    ~neverAccepted=["Wait"],
    ~step,
    ~title="Views only",
    ~views=[("shop", shown)],
    ~statusDoc=Doc.of,
    ~actionDoc=Doc.of,
    ~errorDoc=Doc.of,
  )

let verifySample = () =>
  Formal.sample(
    ~init=Cart,
    ~actions,
    ~step,
    ~title="Sample",
    ~status=shown,
    ~statusDoc=Doc.of,
    ~actionDoc=Doc.of,
    ~errorDoc=Doc.of,
    ~runs=5,
    ~steps=3,
  )

// What `verify` prints, `table` and `diagram` do not change with the
// meanings.
let testTheMeaningsChangeOnlyThePage = () => {
  let plain = Formal.verify(~init=Cart, ~actions, ~step, ~status=shown)
  let meant = verifyShop()
  Test.equal(Formal.table(meant), Formal.table(plain))
  Test.equal(Formal.diagram(meant), Formal.diagram(plain))
  Test.equal(Formal.paths(meant), Formal.paths(plain))
  Test.equal(Formal.page(plain)->String.includes("## Statuses"), false)
  Test.equal(Formal.page(meant)->String.includes("## Statuses"), true)
}
"###;

#[test]
fn formal_shows_the_meanings_of_statuses_actions_and_errors() {
    // FV13b, D267 (aq): `~statusDoc`, `~actionDoc` and `~errorDoc` give the
    // meanings that the page, `--json` and the player show, each the first
    // paragraph of a doc comment; a name with none has an empty meaning.
    let dir = package(
        "formal-meanings",
        &[
            ("src/main.hex", MAIN),
            ("src/shop.hex", SHOP_DOCS),
            ("src/shop.test.hex", SHOP_DOCS_CHECKS),
        ],
    );
    let run = hex_test(&dir);
    assert_eq!(run.status, 0, "{}{}", run.stdout, run.stderr);
    let pages = hex_verify(&dir, &[]);
    assert_eq!(pages.status, 0, "{}", pages.stderr);
    insta::assert_snapshot!("meanings_pages", pages.stdout);
    let json = hex_verify(&dir, &["--json"]);
    assert_eq!(json.status, 0, "{}", json.stderr);
    let value: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let docs = |k: usize| {
        let check = &value["checks"][k];
        serde_json::json!({
            "function": check["function"],
            "statusDocs": check["statusDocs"],
            "actionDocs": check["actionDocs"],
            "errorDocs": check["errorDocs"],
        })
    };
    let shop = serde_json::json!({
        "function": "verifyShop",
        "statusDocs": [
            {"name": "Cart", "doc": "Nothing is paid yet; the <cart> can | still change."},
            {"name": "Paid", "doc": "The order is paid and waits."},
            {"name": "Gone", "doc": null},
        ],
        "actionDocs": [
            {"name": "Pay", "doc": "Pay for the order."},
            {"name": "Drop", "doc": "Throw it away."},
            {"name": "Wait", "doc": null},
        ],
        "errorDocs": [
            {"name": "AlreadyPaid", "doc": "It was paid already."},
            {"name": "Busy", "doc": null},
            {"name": "Missing", "doc": "The order is <gone> | lost."},
        ],
    });
    assert_eq!(docs(0), shop);
    assert_eq!(docs(1)["statusDocs"], serde_json::Value::Null);
    assert_eq!(docs(1)["actionDocs"], shop["actionDocs"]);
    assert_eq!(docs(1)["errorDocs"], serde_json::Value::Null);
    // Views have no meanings of their own: no statuses.
    assert_eq!(docs(2)["statusDocs"], serde_json::json!([]));
    assert_eq!(docs(2)["actionDocs"], shop["actionDocs"]);
    assert_eq!(docs(2)["errorDocs"], shop["errorDocs"]);
    // A sample carries them as `verify` does.
    assert_eq!(docs(3)["function"], "verifySample");
    assert_eq!(docs(3)["statusDocs"], shop["statusDocs"]);
    assert_eq!(docs(3)["actionDocs"], shop["actionDocs"]);
    assert_eq!(docs(3)["errorDocs"], shop["errorDocs"]);

    // The player: the status's meaning under it, each action's in its
    // tooltip and under its group, each error's in its tooltip and listed,
    // all escaped.
    let player = play(&dir, &[]);
    let (status, start) = get(&player, "/verifyShop");
    assert_eq!(status, 200);
    let state = section(&start, "state");
    assert!(
        state.contains(r#"<p class="dim meaning">Nothing is paid yet; the &lt;cart&gt; can | still change.</p>"#),
        "{state}"
    );
    // FV43: the steps have the meanings in their branches' tooltips; the
    // actions with their errors are on the Map tab.
    let steps = section(&start, "trace");
    assert!(
        steps.contains("<a class=\"action mono\" href=\"/verifyShop?t=0\" title=\"Cart → Paid\nPay for the order.\">Pay</a>"),
        "{steps}"
    );
    let (_, start_map) = get(&player, "/verifyShop?tab=map");
    let actions = section(&start_map, "actions");
    for says in [
        r#"<span class="name" title="Pay for the order.">Pay<span class="dim"> 1/1</span></span>"#,
        "<a class=\"action mono\" href=\"/verifyShop?t=0\" title=\"Cart → Paid\nPay for the order.\">Pay</a>",
        r#"<span class="meaning dim">Throw it away.</span>"#,
        // `Wait` and `Busy` have no meaning, so they are as they were,
        // folded as a group whose actions are all rejected (FV38).
        r#"<summary><span class="name">Wait<span class="dim"> 0/1</span></span><span class="dim"> rejected: Busy</span></summary><span class="action rejected"><code>Wait</code><span class="dim"> rejected: Busy</span></span>"#,
    ] {
        assert!(actions.contains(says), "{says}: {actions}");
    }
    let (_, gone) = get(&player, "/verifyShop?t=1");
    let state = section(&gone, "state");
    assert!(!state.contains("meaning"), "{state}");
    let (_, gone_map) = get(&player, "/verifyShop?t=1&tab=map");
    let actions = section(&gone_map, "actions");
    for says in [
        r#"<span class="action rejected" title="Pay for the order."><code>Pay</code><span class="dim"> rejected: </span><span class="dim" title="The order is &lt;gone&gt; | lost.">Missing</span></span>"#,
        r#"<dl class="fields"><dt><code>Missing</code></dt><dd>The order is &lt;gone&gt; | lost.</dd></dl>"#,
    ] {
        assert!(actions.contains(says), "{says}: {actions}");
    }
    // The Map tab: the three lists of the page, then the table, whose
    // headings and cells have the meanings in their tooltips.
    let (_, map) = get(&player, "/verifyShop?tab=map");
    insta::assert_snapshot!(
        "meanings_play_map",
        [
            section(&map, "meaning-statuses"),
            section(&map, "meaning-actions"),
            section(&map, "meaning-rejections"),
            section(&map, "table"),
        ]
        .join("\n")
    );
    assert!(
        map.find(r#"<section id="meaning-rejections">"#) < map.find(r#"<section id="table">"#),
        "{map}"
    );
    // Only `~actionDoc`: one list, and no tooltip of a status or an error.
    let (_, map) = get(&player, "/verifyActionsOnly?tab=map");
    assert!(!map.contains(r#"id="meaning-statuses""#), "{map}");
    assert!(!map.contains(r#"id="meaning-rejections""#), "{map}");
    let table = section(&map, "table");
    assert!(
        table.contains(r#"<th scope="col" title="Throw it away.">Drop</th>"#),
        "{table}"
    );
    assert!(
        table.contains("<td title=\"rejected: Missing\">"),
        "{table}"
    );
    let (_, start) = get(&player, "/verifyActionsOnly");
    assert!(!section(&start, "state").contains("meaning"), "{start}");
    // Views only: actions and errors, no statuses, before the views.
    let (_, map) = get(&player, "/verifyViewsOnly?tab=map");
    assert!(!map.contains(r#"id="meaning-statuses""#), "{map}");
    assert!(
        section(&map, "meaning-actions").contains("<td>Throw it away.</td>"),
        "{map}"
    );
    assert!(
        map.find(r#"<section id="meaning-rejections">"#) < map.find(r#"<section id="views">"#),
        "{map}"
    );
    let (_, start) = get(&player, "/verifyViewsOnly");
    assert!(!section(&start, "state").contains("meaning"), "{start}");
    let (_, sample) = get(&player, "/verifySample?tab=map");
    assert_eq!(
        section(&sample, "meaning-statuses"),
        section(&get(&player, "/verifyShop?tab=map").1, "meaning-statuses")
    );
    drop(player);
    let _ = std::fs::remove_dir_all(&dir);
}
