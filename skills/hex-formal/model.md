# Step `model`: a concept gets a module of its own

Write a new model module: its types, one `step`, its rules, its world
and its check, and join it to the root reducer `App`. The shape of every
part is in `reference.md` section 2; this file says what to do, in which
order, and how to check each part.

**When, and where it sits in the loop:**

- **(1) A change file has a `## <Module> (new)` section,** and `apply`
  reaches it (`apply.md` section 3). This step is part of `apply`: the
  same change file, the same "before" and comparison, and every fact of
  the new module is an Add item. Return to `apply` section 4 when done.
- **(2) The first model of a project,** where nothing was agreed before.
  There is no "before" and no comparison; the page this step produces is
  what product reads first. Say in the report that nothing was compared.

In both, questions go to `spec/questions.md` as always (hard rule 1).

## 1. Before writing

1. **The concept.** One module per concept that has states of its own
   (an order, a session, a plan). A value that only describes another
   module's state is a field of it, not a module.
2. **The sources.** In (1), the change file's items for the module; in
   (2), the request and what the user said. Read the modules it touches
   and their pages (`hex verify <Module>`).
3. **The actors.** Who may act, and how `App` will compute each one
   (`reference.md` section 2, "The actor is computed, not sent").
4. **What leaves and what comes back.** Each effect the shell must run,
   and each piece of news from outside that comes back as an action.

Write these down; they are the start of the report.

## 2. Write, in this order

Run `hex fmt` after each edit; `hex test` compiles from item 2 on, and
checks the rules once the `verify...` function of item 6 exists.

1. **Types** in `<Module>.hex`: `status` and `action` marked
   `@noWildcard`, the actor in each action of the module's own world,
   `error`, `effect` and `outcome` when there are effects, the state as
   `pub opaque type t`, and `make`. Check: an effect carries what its
   client needs, an action is plain data (`reference.md` section 2,
   Types). `status`, `action` and `error` carry `@deriving(Doc)`, and
   each of their constructors a doc comment of one sentence from the
   sources (`reference.md` section 2, Status and views, Meanings).
2. **`step`**, over every pair of status and action, with no `_` arm:
   the compiler refuses one over a `@noWildcard` type and names each pair
   left out. A pair no source decides is a question, not a guess; its
   provisional answer is the one hard rule 1 gives where there is no
   "today": reject it and leave the state as it is. Check: pure (hard
   rule 4), and every rejection an `error` constructor.
3. **Rules** in `<Module>.test.hex`, each a sentence in its list of
   `Formal.verify` and a function with a doc comment that says the same,
   taken from the change file's Add items or the user's words. Only a
   sentence the source states as always holding ("must always", "never")
   is a rule. Behaviour told in prose ("can be reopened, but only once",
   "the customer gets an email") is `step` and one Example-style test
   each. Never invent a rule: one you think the prose implies is a
   suggestion in the report, not a rule in the list.
4. **Witnesses**: one for every rule that says something never happens
   or `if A then B` (the situation must be reachable), and one for each
   status that must be reachable. For an access rule the situation is
   the forbidden attempt, so its witness is a `~reachMove` that the
   attempt is made and rejected ("a stranger tries to close a ticket and
   is refused"). Check: each is reached.
5. **The world**, `~init` and `~actions`, written as `pub let` values
   (`reference.md` section 2, The world is public): the smallest that can
   break each rule. Two of each kind of actor when a rule compares actors
   (the owner and a stranger), one more than a limit when a rule counts.
   List the actions with `Formal.values` where the type allows it, so
   that no constructor is forgotten (`reference.md` section 2, Bounds).
   Write what it leaves out under "Not modelled yet" in
   `spec/questions.md`. A `spec/questions.md` that holds only a stub
   ("None yet.") gets the stub replaced by the first question; an empty
   `spec/changes/` and a missing `spec/archive/` are left alone, since a
   first model has no change file.
6. **`~status`** (one word per status), `~statusDoc`, `~actionDoc` and
   `~errorDoc` (the meanings, from the doc comments of item 1),
   **`~canon`** when the state carries what no rule reads (the effects
   of the last step), `~title`, and the `verify...` function. `~canon` never renames an id; ids that
   are interchangeable are `~symmetry`'s, and only when the count of
   states asks for it (`reference.md` section 2, Bounds).
7. **The spec page golden**, `Test.golden("<Module>.spec",
   Formal.page(report))` in the `verify...` function. In (1), `apply`
   section 6 writes it; in (2), once section 3 below passes, read the
   page whole with `hex verify <Module>` (the same page) and only then
   run `hex test -update`, so that what is written as agreed was read.

## 3. The mutation check

This is the step's own gate: a rule that no wrong `step` can break
checks nothing. For each rule:

1. Run `hex fmt`, so the text you change is the formatted one, then save
   the file: `mkdir -p target && cp src/<path>/<Module>.hex
   target/formal-mutation.hex`.
2. Break `step` the way the rule is meant to catch (let a stranger
   cancel; drop the refund; accept a second charge).
3. Run `hex test`: the rule itself must be reported broken, with a
   trace. Other failures beside it (a plain test, a witness not reached)
   are expected.
4. Restore: `cp target/formal-mutation.hex src/<path>/<Module>.hex`, then
   `cmp target/formal-mutation.hex src/<path>/<Module>.hex` prints
   nothing, and `hex test` passes. For a file git tracks, `git diff` of
   it shows only the intended change.

Keep no mutation in the code. List each as rule and mutation in the
report. A rule no mutation breaks stays in the list, and the report says
so: deleting it would be hard rule 2.

**A tagged `step`, checked by the script.** Once the rules pass, tag
the line of `step` each one is meant to catch, so the same check can
be run again without editing by hand:

```hex
if !isAdmin(actor) { return Error(NotAdmin) } // @m onlyAdminShips
let refunded = s.refunded + amount // @m dropRefund := let refunded = s.refunded
```

`// @m id` drops that line. `// @m id := replacement` writes
`replacement` in its place. Two tags that must change together, because
one guard backs the other up, go in `mutants.json` beside the file:
`{"pairs": [["onlyAdminShips", "alsoThisGuard"]]}`.

From the package, with `CHECK` a part of the green function's name,
the one without `~expect`. The script is `mutants.mjs` beside this
file, not a file of the package:

```sh
CHECK=verifyRulesHoldInEveryReachableOrder \
  node mutants.mjs src/domain/Order.hex
```

The script copies the package,
applies one mutant at a time, and runs `hex verify <Module> --json`.
It reads that document. A mutant is killed when that check's
`problems` is not empty, or a witness the unmutated run reached is no
longer reached. One that still holds every rule and reaches every such
witness survives, and the report says so. The unmutated model must
hold and reach them first, or the script stops. `ONLY=onlyAdminShips`
runs one mutant. `DEPTH` and `SYMMETRY` are passed through, for a check
that reads them (`reference.md` section 2, Bounds).

`hex verify` still runs every `verify...` function of the module. The
script judges only the check `CHECK` names. Name the green check, not
`verify`, or a bug-matrix function is what gets judged. `Formal.sample`
is not this check.

## 4. What wiring will need

`wire` (`wire.md`) reads the model from outside the domain; the formats
are in `reference.md` section 2:

- an effect carries everything its client needs, its target included
  (`Charge(order, amount)`, not `Charge(amount)`);
- the world (`~init`, `~actions`, the wrapped `step`, `~canon`,
  `~views`, `~screen`) is `pub let` in the test file;
- actions are plain data, with no functions inside;
- a machine made while the program runs is made by an action that
  carries its id (`wire.md` section 2, item 6);
- field accessors and one `restore` are written only by `wire`
  (`wire.md` section 2, item 5).

## 5. Join the root reducer

A project with one model module has no `App`: that module is its own
root. `App` is written when a second machine arrives, or before `wire`
(`wire.md`, "Before starting"). From then on the project is one app made
of several models: `App` is the root, each module keeps its own model
check, and `App`'s `~screen` gives the map a reader starts from
(`reference.md` section 2, "Status and views"). A new module joins
`App`: its state in `App.t`, its actions in `App.action`, a view in
`App`'s `~views`, the new machine in `App`'s world, and, when a user
can be said to be in it, a screen in `App`'s `~screen` named exactly as
the module, so that the map links to its model. `App` passes actions on
and holds only what concerns two machines at once (`reference.md`
section 2, Modules). In (1) the change file has an `## App` section for
this; if it has none and `App` must change, stop: the change file has a
gap, back to `change`.

## 6. Do not

- Invent a rule or a policy (hard rule 1).
- Write a `_` arm, or a binding that is not used, to get past the
  compiler: each pair is decided or is a question.
- Shrink another module's world to keep a run small (hard rule 2). When
  `App`'s state count explodes, report the count; `Formal.sample` and the
  bounds (`reference.md` section 2, Bounds) hide states, so choosing them
  is the user's call. A green sample is not a pass: one missed a bug
  whose shortest trace `verify` found at 10 steps (`reference.md`, "A
  sample does not stand in for verify").

## 7. Report

- The summary line of the new check and of `App`'s when there is one,
  as printed.
- The rules and witnesses, by sentence, and where each came from.
- The world, and what it leaves out.
- The mutations, as rule and mutation, and any rule none could break.
- The branches of `step` that no step of the world ran (`hex test -cover
  -run verify`; `reference.md` section 2, Bounds), each as a world too
  small, with what was added, or as code no action reaches.
- The questions raised, by number, and any rule suggested, not added.
- What was not done; in (2), that nothing was compared.
