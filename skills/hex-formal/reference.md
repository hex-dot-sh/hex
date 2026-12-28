# Formal models: project conventions

How a project that checks its product rules with `Formal` is laid out,
and how a model is shaped. It is the reference for people and for the
skill `hex-formal`, whose folder it sits in and whose steps (change,
apply, counterexample, model, wire) read it (D267 (ac)). The names, the
arguments and what each prints are in the spec (Standard library,
section 7, "Formal models"); where this document and the spec differ,
the spec is right.

Product logic is written as a state, actions and one `step`, and
`Formal.verify` tries every action in every state a small world can
reach. **This is an exhaustive check of a small world, not a proof for
every size.** A rule that holds for two users and two orders may break
for three. Every report prints its bounds, and nothing here may say
"verified" without them.

The worked examples are `examples/formal/order/` and
`examples/formal/jsonstore/` in the Hex repository; the code below is
taken from them.

## 1. Layout of a project

```
myapp/
  hex.toml
  spec/
    changes/           change files in flight (section 4)
    archive/           change files already applied
    questions.md       questions for product (section 5)
  src/
    main.hex
    domain/            pure models: state, action, error, step
      Order.hex
      Order.test.hex   the rules and Formal.verify
      testdata/        golden spec pages
    clients/           things with effects: payment provider, mail
    shell/             routes, storage, wiring
```

- **`src/domain/`** holds the models: one module per concept, each with
  its `.test.hex`, and the root reducer `App`. A domain module names
  other domain modules and the core modules, and nothing with effects:
  no module of `clients/` or `shell/`, and no built-in module that does
  io (`Http`, `Fs`, `Sqlite`, `Postgres`, `Process`), reads the clock
  (`Date.now`, `Time.now`) or draws a random value (`Crypto`).
- **`src/clients/`** talks to the world outside: a payment provider, a
  mail service.
- **`src/shell/`** is the rest of the program: routes, storage, and the
  wiring that saves what `App.step` returns, runs its effects through a
  client, and sends the answers back to `App.step` as actions.

The direction is shell to domain and shell to clients; the domain names
neither. The compiler does not check this layering. It does refuse
modules that use each other in a cycle (reference, section 9), but
nothing stops `Order.hex` from calling `Http` (D267 (h), and FV11 was
cancelled). It is a convention, and section 2 says what breaks when it
is not kept.

**Folders are not namespaces.** A module is named by its file alone
(D145): `src/domain/Order.hex` is `Order`, and so is `src/Order.hex`.
Module names are unique in a package, so `domain/Order.hex` and
`shell/Order.hex` cannot both exist; name the second `OrderRoutes.hex`.
Moving a file between folders changes no code.

**Where the examples differ.** `order` follows this layout and is
wired (`wire.md`): its models are in `src/domain/`, its applied change
files in `spec/archive/` (001 to 004), its payment client in
`src/clients/Payments.hex`, and its shell in `src/shell/` (`Tables.hex`,
`Store.hex`, `Routes.hex`, and the gate in `Routes.test.hex`), with the
migrations `hex db generate` wrote in `migrations/app/`. `jsonstore`
predates the layout: it is a model only, with a flat `src/`
(`src/Trail.hex`, `src/App.hex`), no clients, no shell and a `main.hex`
that does nothing, and its worlds are private `let`s. Read its `src/` as
`src/domain/`.

## 2. Shape of a model

### Modules

- **One module per concept** (`Session`, `Order`, `Billing`, `Trail`),
  checked on its own in a small world of its own in its test file.
- **One root reducer, `App`, per database.** Its state holds every
  module's state, its actions are nested variants, and its `step` passes
  each action on and handles only what crosses modules. Rules across
  modules are checked there, in a poorer world than each module's.
- **Modules do not read each other.** What one needs from another, `App`
  gives as a parameter. `Trail` does not know `Billing`; `App` passes
  the plan's limit (`jsonstore/src/App.hex`):

```hex
// `Trail.step`, with the limits of each user's plan.
let onTrail = (app: t, a: Trail.action): result<t, error> =>
  switch Trail.step(
    app.trail,
    a,
    user => Billing.maxCollections(app.billing, user),
  ) {
  | Ok(trail) => Ok({...app, trail})
  | Error(e) => Error(TrailError(e))
  }
```

### Types

A model module has a `status` and an `action` variant, both marked
`@noWildcard`, an opaque `t`, an `error` variant, and when it has
effects an `effect` variant and an `outcome`
(`order/src/domain/Order.hex`, shortened):

```hex
@noWildcard
pub type status =
  | Cart
  | AwaitingPayment
  | Paid
  ...

/** An order. Outside this file only `make` and `step` make one. */
pub opaque type t = {
  owner: owner,
  status: status,
  total: int,
  // The provider was asked to charge, and has not answered yet.
  charging: bool,
  captured: int,
  refunded: int,
}

/** What the outer layer must do once the new state is saved. */
// Each carries the order's id, then the amount.
pub type effect = Charge(int, int) | PayBack(int, int)

pub type outcome = result<(t, array<effect>), error>
```

`opaque` means a state is born only from `make` and `step`, so what
`verify` checked is every state the program can have; `restore` (below)
is the one exception. The test file still reads its module's fields
(D268).

- **An effect carries its target** (D267 (ag)): everything `step`
  decided that its client needs to act, including which thing it is
  about: `Charge(order, amount)`, not `Charge(amount)`, so the shell adds
  nothing from the request. What the model does not hold (an email
  address, a name to print) the client looks up from that id; a value is
  not added to the state only for an effect to carry it.
- **Actions are plain data,** with no functions inside, so that routes
  and tests can build and print them.
- **Comments on constructors are `//` for now.** A `/** */` above a
  constructor of a variant gets the warning "this doc comment is not
  followed by an item", because meanings from constructor doc comments
  are not built yet (D267 (x)). Use `/** */` on types, functions and
  rules.

**Reading a state back.** Storage reads a state through field accessors
and one `restore` function of the module (D267 (ae)). They are written
only by the `wire` step (`wire.md` section 2). An accessor that a rule or
a view of another module reads (`App` reads a ticket's owner) is part of
the model instead: an Add item of the change. `restore`'s doc comment says
that only storage calls it: it is a third way to make a state, outside
what the checker saw, and the gate of `wire` is what covers it.

### One `step`, total and pure

```hex
pub let step = (s: t, a: action): result<t, error> =>
  switch (s.status, a) {
  | (Anonymous, Login(member)) => Ok({...s, status: LoggedIn(member)})
  | (Anonymous, Logout) => Error(NotLoggedIn)
  | (LoggedIn(_), Login(_)) => Error(AlreadyLoggedIn)
  | (LoggedIn(_), Logout) => Ok({...s, status: Anonymous})
  }
```

(`order/src/domain/Session.hex`.) Every pair of status and action is
written. `@noWildcard` on `status` and `action` (D267 (v)) makes the
compiler refuse `| _ =>` over them, and a binding name that is not used,
in any `switch` outside the test files, so a constructor added later must be
decided wherever it is matched. Error types and `Actor.t` are not
marked. The compiler finds product questions this way: marking
`Session.action` made `App.step` name `Login` and `Logout` for the
system, which became question 3 in `order/spec/questions.md`.

**`step` is pure, and nothing checks it** (D267 (h)). If `step` or a
rule reads the clock, a file, a database or the network, or draws a
random value, what `verify` reports says nothing about production, and
no tool tells you.

- **Rejections are variants,** `Error(LoginRequired)`, not strings, so
  they show in the spec table.
- **Effects are returned, not run.** `step` returns the new state and
  what the shell must do (`Charge(s.id, s.total)`); the answer comes back as
  an action (`PaymentConfirmed`, `PaymentFailed`).
- **Time and randomness are data.** The clock is part of the state
  (`Trail`'s `Tick`) or of an action; a draw is made by the shell and
  carried by its action (`Pull(user, roll)`), so `verify` tries every
  outcome. What is checked is what can happen, not how likely it is; a
  table of odds is an ordinary test.
- **The actor is computed, not sent.** An action says where it came
  from, and `step` works out who acts from the state. Nobody sends "I
  am member 7" (`order/src/domain/App.hex`):

```hex
@noWildcard
pub type action = Browser(string, request) | System(request) | Provider(request)

/** One step of the whole app: action `a`, with where it came from. */
pub let step = (app: t, a: action): outcome =>
  switch a {
  | Browser(id, InSession(sa)) => inSession(app, id, sa)
  | Browser(id, OnOrder(order, r)) =>
    onOrder(app, try browserActor(app, id), order, r)
  ...
```

Inside a module the actor may be part of the action
(`Checkout(Actor.Member(1))`), so that the module's own world can try
every actor; `App` builds those actions and never takes them from
outside.

### Effects in `Formal`

`Formal` knows no effects (D267 (e)). A model with effects checks the
pair (state, effects of the last step), and `~canon` forgets the effects
so that one state is one state. A rule about effects is a rule of
`~moves`, which sees what `step` returned
(`order/src/domain/Order.test.hex`):

```hex
type checked = (t, array<effect>)

let start: checked = (make(~id=1, ~owner=BySession("s1"), ~total=100), [])

let formalStep = ((s, _): checked, a: action): outcome => step(s, a)

let forget = ((s, _): checked): checked => (s, [])
```

**The world is public** (D267 (ad)): the `~init` value, `~actions`, the
wrapped `step`, `~canon` and `~views` are named `pub let` values (and
`pub type checked`) in the module's `.test.hex`, because the gate of
`wire` reads them from another test file, as `App.actions` and
`App.start` (`wire.md` section 3). `start` returns the state alone
(`App.t`), and the check wraps it: `~init=(App.start(), [])`.
`jsonstore`'s are private (section 1).

### Rules

Each rule is a name and a plain function, in one of five lists of
`Formal.verify`:

| List | Holds when | Example (order) |
| --- | --- | --- |
| `~always` | true in every reached state | "money stays in bounds" |
| `~moves` | true for every step tried, rejected ones too: `(before, action, result)` | "only an admin ships" |
| `~reach` | true in at least one reached state (a witness) | "an order can be shipped" |
| `~reachMove` | true for at least one step tried | "a late confirmation is paid back" |
| `~alwaysReach` | from every reached state, a state where it is true can still be reached | "an order can still end" |

Write them so that a product person can read them: the name is one
plain sentence, the function has a doc comment that says the same, and
the body is short. Access rules are `~moves`, because they are about
who did a step:

```hex
/** Only an admin ships. */
let onlyAdminShips = (_: t, a: action, r: outcome): bool =>
  switch (a, r) {
  | (Ship(Actor.Admin), _) => true
  | (Ship(_), Ok(_)) => false
  | _ => true
  }
```

`~moves` and `~reachMove` see every step that was tried, a rejection
included, as a `result`. A rule about a step that was accepted treats a
rejection as not its case. With a few such rules, write that in the
rule. `order` does (`Session.test.hex`, `keepsItsSession`): a rejection
does not break the rule, so the `Error` arm is `true`.

```hex
let keepsItsSession = (s: t, _: action, r: result<t, error>): bool =>
  switch r {
  | Ok(next) => id(next) == id(s)
  | Error(_) => true
  }
```

On a `~reachMove` witness the same arm is `false`: a rejection is not
the step the witness is looking for. With many such rules, wrap the
list once and keep the rules themselves on the state after an accepted
step. There is no `Formal.accepted`. This wrapper is the pattern.

```hex
let onAccepted = (
  rules: array<(string, (t, action, t) => bool)>,
  rejected: bool,
): array<(string, (t, action, result<t, error>) => bool)> =>
  rules->Array.map(((name, rule)) => (
    name,
    (before, action, result) =>
      switch result {
      | Ok(after) => rule(before, action, after)
      | Error(_) => rejected
      },
  ))
```

Pass `onAccepted(moves, true)` as `~moves` and `onAccepted(witnesses,
false)` as `~reachMove`.

`_` is allowed here: rules live in the test file, where `@noWildcard`
does not apply. There are no temporal operators; "shipped only after
paid" is a rule of `~moves`, and a deadline is a counter in the state.

### The `verify...` function

A model check is a function of the test file whose name starts with
`verify`, takes nothing and returns the report (D267 (u)). `hex test`
fails it when the report has a problem. `Formal.verify` is always
written with its module name (`order/src/domain/Session.test.hex`):

```hex
let verifyRulesHoldInEverySession = () => {
  let report = Formal.verify(
    ~init=make("s1"),
    ~actions,
    ~step,
    ~always=[("a session acts as its guest or member", actsAsItsSession)],
    ~moves=[("a browser keeps its session", keepsItsSession)],
    ~reach=[("a member can log in", isLoggedIn)],
    ~alwaysReach=[("a session can always log out", s => !isLoggedIn(s))],
    ~title="Session",
    ~status=s => if isLoggedIn(s) { "LoggedIn" } else { "Anonymous" },
  )
  report
}
```

Keep the spec page in a golden, so that a change to the model shows in
the diff: `Test.golden("Billing.spec", Formal.page(report))` before
`report` (`jsonstore/src/Billing.test.hex`).

### Status and views

- **`~status`** names the status of a state for a model of one machine
  (an order's status, not its total), and `~title` the page. With them,
  `hex verify` draws a table (status by action) and a diagram (D267
  (w)). Without `~status` or `~views`, the page has only the rules and
  the bounds.
- **`~views`** is for the root reducer, which has no one status: one
  view per machine, each drawing only the steps that change it (D267
  (y), (z)). From `order/src/domain/App.test.hex`:

```hex
pub let views = [
  ("order 1", ((app, _): checked) => statusOf(app, 1)),
  ("order 2", ((app, _): checked) => statusOf(app, 2)),
  ("session s1", ((app, _): checked) => sessionOf(app, "s1")),
  ("session s2", ((app, _): checked) => sessionOf(app, "s2")),
]
```

A status is one word (`Member7`, not `logged in as 7`), because it
names a state of the Mermaid diagram.

- **`~column`** names an action's column when the action holds an id as
  a constructor: a view names its columns by constructor path, so
  `BounceSpike(Mb0)` to `BounceSpike(Mb3)` are four columns of the same
  move. ``~column=a => `${a}`->String.split("(")[0]`` names each by its
  constructor; any text will do, and actions given one name share a
  column, in the tables, the diagrams, the page's `## Actions` and the
  player's groups (D357 (c)). `~neverAccepted`, `paths` and `follow`
  stay by constructor.

- **`~screen`** is the high-level map of an app of several models, on
  the root reducer only: where one user is, named by the module that
  handles it, so that the player opens on `Session -> [Login] -> Trail`
  and each screen links to that module's own model check (D358 (c)).
  Name a screen exactly as the module (`"Session"`, not `"login page"`)
  when it has one; a screen with no module is plain text. Only the
  player draws it; the page, goldens and `--json` do not change. From
  `jsonstore/src/App.test.hex`:

```hex
let screen = (app: t): string =>
  switch userOf(app, "b1") {
  | Some(_) => "Trail"
  | None => "Session"
  }
```

The views stay for the detail of each machine; the player folds them
under the screen map.

**Meanings.** The page names a status, an action and a rejection by a
constructor's name, which a product person cannot read alone. Each
constructor of `status`, `action` and `error` has a doc comment above
it, one sentence saying what it is, and the three types carry
`@deriving(Doc)`:

```hex
@noWildcard
@deriving(Doc)
pub type status =
  /** The order is in the cart: nothing is charged. */
  | Cart
  /** The order is checked out and the provider was asked to charge. */
  | AwaitingPayment
  ...
```

The check passes them on (`order/src/domain/Order.test.hex`):

```hex
  ~statusDoc=((s, _): checked) => Doc.of(status(s)),
  ~actionDoc=Doc.of,
  ~errorDoc=Doc.of,
```

- The page then has `## Statuses`, `## Actions` and `## Rejections`
  before its table, `--json` has `statusDocs`, `actionDocs` and
  `errorDocs`, and the player shows a meaning where it shows the name.
- The meaning is the first paragraph of the doc comment. An empty
  Meaning cell is a constructor without one.
- A meaning is a sentence of the spec page, so it comes from a source
  like every other fact (`counterexample.md` section 2): say what the
  constructor is in the words the change file uses, and do not write
  policy into it that no source states. When no source says what a
  constructor means, that is a question.
- `Doc.of` gives the doc of the outermost constructor. For the root
  reducer, whose action wraps another (`Browser(id, OnOrder(order,
  r))`), pass a function that reaches the constructor meant, or leave
  `App` without them: its views show the machines, and each machine's
  own page carries its meanings.

### Bounds

The world is `~init` and the actions in `~actions`: keep both small
(two users, two orders, one amount). When the states are finite, as in
every `order` world, no bound is needed and every reachable state is
checked. Otherwise the bounds below.

**List the actions by their type** where that is the whole list:
`Formal.values` gives every value of a type that has `@deriving(Values)`
(written in the production module, on the type and on every type inside
it), in the order its constructors are declared, so a constructor added
later cannot be missing from the world. An `int` takes each of `~ints`
and a `string` each of `~strings`, the same ones everywhere in the type.
A place that needs other values is composed by hand from the type
inside it (`order/src/domain/App.test.hex`):

```hex
let onOrder: array<orderRequest> = Formal.values()
for order in [1, 2] {
  for r in onOrder { all->Array.push(OnOrder(order, r)) }
}
```

Adding the derive and listing the same actions this way is a `World:`
item that says nothing is added or removed (section 4;
`order/spec/archive/004-the-world-is-listed-by-the-type.md`). A
constructor of the outer type written by hand (`OnOrder` here) is still
yours to remember.

The bounds:

- **`~within`** keeps a clock or a counter finite: a state outside it is
  checked by every rule but not expanded.
- **`~maxDepth=n`** checks every state up to `n` steps; the report says
  "every state up to n steps", not "every reachable state".
- **`~maxStates`** (1,000,000 by default) stops a run that grew too big,
  and fails it. A low one also stops a bug early
  (`jsonstore/src/Trail.test.hex`):

```hex
  // The world's bound: the clock is not run past 3.
  ~within=(s: t) => s.now < 3,
  // 19,060 states when the rules hold. A wrong summary makes states that
  // should be one look different (bug 2 made more than a million), so the
  // run stops early instead of taking a minute.
  ~maxStates=50000,
```

**A deeper run** is the same green check with a larger `~maxDepth`, not
a second model and not a sample. The check reads the depth from the
environment, so the daily run and a deep one are one function. Say the
variables in the first comment of the test file.

```hex
let depth = (): option<int> =>
  switch Env.get("DEPTH") {
  | Some("all") => None
  | Some(text) => Int.parse(text)
  | None => Some(10)
  }
```

`~maxDepth?` does not parse, so a missing depth is a number no run
reaches: `~maxDepth=depth()->Option.getOr(1000000)`. `DEPTH=all` is
every state the other bounds allow, until `~maxStates`. Run that one
function, and use `-release` when the world is large:

```sh
hex test -run verifyRulesHold                    # the daily depth
DEPTH=12 hex test -release -run verifyRulesHold  # deeper
DEPTH=all hex test -release -run verifyRulesHold # no depth bound
```

`-run` matches any part of the name. Pass the green check's name. A
pattern of `verify` also runs the bug matrix.

`SYMMETRY=1` is the same for `~symmetry`. An `option` cannot be passed
to `~symmetry=?`, so the function contains two calls of
`Formal.verify`, one with `~symmetry` and one without, and
`Env.get("SYMMETRY") == Some("1")` picks. A world small enough without
it stays without it.

**`~alwaysReach` is weak under a bound.** A state that was not expanded
counts as able to reach any goal, so when every state can step into the
`~within` edge, the rule passes whatever the model does. Use `~canon`,
or a `~within` whose edge really is the goal, or check the rule in a
world of its own with no cut, as `Trail.test.hex` does in
`testAUserCanAlwaysRemoveTheirData` (the clock run to 2 with
`Formal.replay`, then stopped).

**`~canon`** maps a state to the one stored, so that states that differ
only in what no rule reads (the effects of the last step) count once. It
forgets; it must never rename an id. The state stored is
`canon(step(s, a))`, so after a renaming the next action of a trace
would name the ids by their new names, and the trace would no longer be
a run of `step`: its `replay:` line, `Formal.paths` and `Formal.follow`
would be wrong with it.

**`~symmetry`** is for interchangeable ids: fresh ids (the second
member, the third mailbox) that `step`, every rule, `~within`,
`~status`, each view and the list of actions treat alike. It gives a
state a key; states with one key are explored once, and the first one
found stands for the rest, so traces stay runs of `step`. Build the key
from the ids by value, in the test file:

```hex
pub let alike: App.t => App.t = Formal.symmetric([
  Symmetry.ids([Member(2), Member(3)]),
  Symmetry.ids([Mb1, Mb2, Mb3]),
])
// ...
  ~symmetry=alike,
```

- The state's type and every type inside it carry
  `@deriving(Symmetry)`, where each is declared. That is an Add item of
  the change file when the types are agreed code.
- An id needs a type of its own (`type member = Member(int)`,
  `type mbid = Mb0 | Mb1 | Mb2`). An `int` that is an id cannot be told
  from a count; a model with `int` ids wraps them first, which is a
  change to its types and so a change file of its own.
- Leave out of a group every id that anything names: the owner's
  mailbox when a rule says `Mb0`, the admin when `step` compares with
  it. A group of one id is no group.
- The summary line then says "up to ~symmetry", and so does the page.
  Keep it in the report: it is a bound of the claim (hard rule 3).
- `Formal.verify` checks the key as it goes (a state merged into
  another is checked with the rules, and some of them against the state
  stored), and reports a `Symmetry` problem when they differ. That
  catches a rule or a `step` that names an id; it does not catch every
  such mistake, because the steps from a merged state are not tried.
  So when the world without `~symmetry` is small enough to check, run it
  once without and compare: the same rules hold and the same witnesses
  are reached. Say in the report whether that was done.
- Use it when the count of states is the problem, not before: a world
  small enough without it stays without it.

**Actions never accepted.** An action constructor of `~actions` that
`step` accepts in no state fails `verify` with a `NeverAccepted`
problem: a guard is too strict, or the world too small to reach the
state that allows it. An action that no state should accept, such as
one only a planted bug accepts, goes in `~neverAccepted`; one listed
may still be accepted, so a bug matrix needs no second list, and no
`never_*` witnesses are needed for it. A name there that is no
constructor of `~actions` panics. `Formal.sample` only warns.

```hex
  ~neverAccepted=["PreviewAsInvitee"],
```

**A bug matrix as model checks.** Each planted bug is a `verify...`
function given `~expect`: the rules it breaks with the length of each
shortest trace, and the depth of the deepest (`~maxDepth`). The check
passes when and only when the run finds exactly those, so the matrix is
in `hex verify`, `--json` and the player, and a run cut at a bug's depth
does not need its actions listed in `~neverAccepted`.

```hex
let verifyBug5 = () =>
  check(~bugs=[B5], ~maxDepth=Some(9), ~expect=[("lockedPersonInactive", 9)])
```

Each planted bug is its own `verify...` function, so
`hex test -run verifyBug5` runs that one. The green check is the
function without `~expect`. Running the matrix is not a deeper run of
the green check.

**What the world never runs.** A check that passes says nothing about a
branch of `step` that no step of the world entered. Measure it with the
coverage `hex test` already has, on the model checks alone:

```sh
hex test -cover -run verify               # a share per function
hex test -coverprofile c.out -run verify  # and each block, in c.out
```

Read the functions of the domain modules that `step` runs: one below
100% has a branch never entered. In `c.out`, a line that ends in ` 0`
is such a block: `src/domain/Order.hex:131.5,131.10 1 0` is line 131,
columns 5 to 10. For each block, one of two is true, and the report
says which:

- The world is too small: an action or a value is missing from
  `~actions` or `~init` (no action by an admin, no second order). Add
  it, and the block runs.
- No action can reach it: an error `step` returns for a state it never
  builds, a pair the types allow and the reducer rules out. Leave the
  code, name the block in the report; removing it is a change of its
  own.

Accessors, `restore` and everything in `clients/` and `shell/` show 0%
under `-run verify`: a model check does not run them, and that is not a
finding. `-run` takes a part of the name, so this runs every function
whose name has `verify` in it.

**A sample does not stand in for verify.** `Formal.sample` checks only the
states its runs met, and it cannot carry `~reach`, `~reachMove` or
`~alwaysReach`. On a model larger than `order`, a bug whose shortest
trace was 10 steps was found by `verify` at that depth and missed by a
sample of 2000 runs of 30 steps. A green sample is not evidence that a
rule holds, and it is not how a bug matrix or a mutation run is
checked. Use it only when `verify` does not fit, and quote its line,
which never says "every reachable state".

## 3. What was learned writing models

- **No history in the state.** `~moves` already sees the state before,
  the action and the result, so a variable for the last action is not
  needed. A ghost counter that only a rule reads belongs in a rule of
  `~moves`, not in the state: storing one nearly doubled a real model
  (67,372 states against 35,754 at 10 steps).
- **A choice is a parameter of an action.** What a TLA+ or Quint spec
  picks with `nondet` is carried by the action
  (`AcceptInvite(email, mailbox)`), and `~actions` lists the values.
- **A counter with no limit is cut by `~within`.** Its states past the
  cut are still checked, not expanded.
- **Test the rules themselves.** A rule `if A then B` passes untested
  when `A` never happens, so give it a branch witness in `~reachMove`
  ("a late confirmation is paid back"). A bug the checker found needs
  no test of its own: the rule that caught it checks it in every state
  of the world (`counterexample.md` section 3). JsonStore's tests that
  pin its first bugs' traces (`testEntriesOutOfTimeOrder` in
  `Trail.test.hex`) predate this. A bug matrix goes further: `step` takes a set of
  bugs to put back, and each must break the expected rule at the
  expected length; such a test calls `Formal.verify` in a `test...`
  function and compares `Formal.problems(report)`, as
  `testQuestionADowngradeOverTheLimit` does. Mutation testing is a
  script outside Hex that changes marked lines and rebuilds; it is
  practical because a debug build of that model took about 0.4 seconds.
- **Each module gets the rich world, `App` the poor one.** Every action
  by every actor is tried in `Order`; `App` has two browsers and two
  members, and its rules are only those across modules.
- **Fewer states after a fix is a good sign.** A wrong summary makes
  states that should be one look different (JsonStore: 140 thousand,
  75 thousand, then 19 thousand states as its bugs were fixed).
- **A rule is reported once,** with its shortest trace, so one bug can
  hide another of the same rule. Rerun after each fix.
- **A cell with two outcomes is hidden state.** "to AwaitingPayment;
  rejected: LoginRequired, NotAllowed" means the status alone does not
  decide the action. When the actor is part of the action, one table
  per actor (`Formal.table` with `~only`) reads better than one where
  most cells say `NotAllowed`.

## 4. Change files

A change to a model is written first as a file in `spec/changes/`,
without code, and moved to `spec/archive/` once applied. A file is named
`NNN-slug.md`: three digits, one more than the highest in `spec/changes/`
and `spec/archive/` together, and a few words joined by `-`
(`001-late-confirmation.md`). It keeps its name, number included, when
it moves to `spec/archive/`, and a number is never reused (D267 (ac)).
Rules are named by the sentence they have in the test file; a rule not
named under Change or Remove is not weakened or removed by applying the
file.

**When a change file is needed.** Whenever a fact of the spec page
changes: a table cell, a move, a rule, a witness, an effect. That
includes a fix of `step`, because product reads the page. A rewrite of
`step` after which the facts of `hex verify --json` and the goldens are
identical needs none; the empty comparison is its evidence, and is shown
in the report.

```markdown
# Change: <what changes, in one line>

## Why

<What product wants, or the trace the checker found, one numbered
action a line, and what is wrong with where it ends.>

## <Module> (new, when the module is new)

### Add

- status `<Name>`: <what it means>
- action `<Name>`, by <actor>: from `<Status>` to `<Status>`
- effect `<Name>(...)`, error `<Name>`
- rule "<sentence>": <what it says>, or witness "<sentence>"

### Change

- `<action>` on `<status>`: was <old>, now <new>
- rule "<sentence>": <how it changes>
- World: <what `~init`, `~actions` or a bound gains>

### Remove

- <item>, or `- nothing`

## Examples

- <actions in order>: <status and effects after them>
  (`<test name>` in <Module>.test.hex)

## Questions for product

<What the change leaves open, pointing to spec/questions.md by number.>
```

Items of the format:

- **Empty:** an empty Add, Change or Remove is written `- nothing`, not
  left out (D267 (ac)), so that "nothing" is said, not forgotten.
- **World:** a change of a module's world (`~init`, the values of
  `~actions`, `~within`, `~maxDepth`, `~maxStates`) is a Change item that
  starts with `World:`, in that module's section. Growing is allowed and
  reported. Shrinking hides states from every rule, so it needs the
  user's yes, quoted in the item. A world built another way that holds
  the same states (a `make` with a new argument) is a `World:` item too,
  saying that nothing is added or removed.
- **A field:** a field a state gains or loses is an Add or Remove item,
  as a constructor is (``field `id` of an order: the number it is known
  by``).
- **A rule whose body changes and whose meaning does not** (a pattern
  that follows a constructor's new shape) is still named under Change,
  with "the meaning does not change": the guard of `apply` reads every
  rule body that changed, and an unnamed one stops it.
- **An Example of an earlier change** whose test must change is a Change
  item that names the test and the change file it came from; Examples
  change only through a change file.
- **Dead constructors:** a status, action, error or effect that nothing
  produces any more is a Remove item, and is deleted from the code in
  the same change; the compiler names every place that still mentions
  it. It is never kept to keep a table column, because a column nobody
  can reach says something false.
- **A module that embeds the changed one** (the root `App`) with no code
  change of its own: when its facts change (table, views, counts of
  rules or witnesses), it gets its own section, with items written
  `follows <Module>: ...`; when the comparison shows no change for it, it
  gets no section. This keeps every line of the comparison named by an
  item. When its own code must change with it (a `make` that takes other
  arguments), those are ordinary Change items of its section, beside the
  `follows` items.
- **An item nobody decided:** an item that rests on a provisional answer
  ends with `(provisional, question N)`. When the question has no
  provisional answer (hard rule 1 says stop), the item is written
  `- undecided (question N): <what is not known>`, and the line under
  the title is `Status: waits for question N`. `apply` does not start on
  a file that has a `Status:` line. When the user answers, the item is
  rewritten as decided and the line removed, in the `change` step.

Filled in:
`order/spec/archive/001-late-confirmation.md`, whose Why is the
three-step trace that ends with the provider's news rejected on a
cancelled order. Two of its four Change items, and its Examples:

```markdown
### Change

- `PaymentConfirmed` on a `Cancelled` or `Expired` order whose charge is
  still running: was rejected, now goes to `RefundDue` with the effect
  `PayBack`
- rule "money taken has a purpose": `RefundDue` is a purpose too

## Examples

- Checkout, Expire, PaymentConfirmed: status `RefundDue`, effect
  `PayBack(100)`; then RefundDone: status `Refunded`
  (`testALateConfirmationIsPaidBack` in Order.test.hex)
```

The test named in Examples says where it comes from
(`// The example of spec/changes/001-late-confirmation.md, as written
there.`), and the code it changed points back (`// (spec/changes/001).`).
For an arm of `step` that spans lines, the pointer goes above its `|`
line; for an item with a `/** */`, above the doc comment, never between
it and the item. A pointer names the folder the file is in: when the
file moves to `spec/archive/`, its pointers are rewritten to
`spec/archive/001` in the same step, so that none points to a file that
is gone. The examples keep
their applied files in `spec/changes/` (section 1), so theirs say
`spec/changes/`.

**A provisional answer** (section 5) is pinned by a test that is an
Example: listed under Examples, a `test...` function. Its comments come
in this order, the pointer to the change file first, then a line that
says `PROVISIONAL` and names the question, so that a search for either
finds it:

```text
// The example of spec/changes/NNN-slug.md, as written there.
// PROVISIONAL (question N of spec/questions.md): <the answer it pins>.
```

## 5. Questions file

`spec/questions.md` holds what product has to decide. **A question is
never answered by a tool or an AI.** When a trace shows a policy nobody
decided, it is written here, not patched until the rules hold. When the
model needs an answer for its rules to hold, it gets a provisional one,
marked `PROVISIONAL` in the code, with a test that pins it, so that the
answer changes in one place when product decides. The provisional
answer exists only so the work can go on: it is the reading that changes
least from what the model does today, and when no reading is clearly
that, the user is asked. It stays a question until the user answers
(section 4 shows its comments).

Each question has a number and a title; where it came from (a rule
broken and its trace as `verify` prints it, the compiler, or a choice
the model had to make); what the model does now, with where and the test
that pins it; and the other answers. A last section, "Not modelled
yet", lists what the worlds leave out. From
`order/spec/questions.md`:

```markdown
## 1. A member logs in from two browsers, each with a guest cart

Rule broken: "a member has at most one open order" (`App.test.hex`), with
login only handing the session's orders to the member:

1. `Browser("s1", InSession(Login(7)))`
2. `Browser("s2", InSession(Login(7)))`

Member 7 now has two carts: the one filled in browser `s1` and the one
filled in browser `s2`.

**Provisional answer** (`App.inSession`, `testTwoBrowsersOneMember`): the
cart brought by the latest login wins, and the member's older open orders
are cancelled. After the trace above, order 1 is `Cancelled` and order 2 is
member 7's `Cart`.

Other answers: the older cart wins; both are kept and the rule changes
("at most one cart", not "one open order"); the two are merged (not
modelled: an order here has a total, not items).
```

**Provisional answer** says what the code does, which nobody decided.
A question the model carries no answer for is written
`**Provisional answer:** none; <check> stays red until this is
answered`. `jsonstore` writes **What the model does now:** in place of
**Provisional answer**, from before this was settled; a new question
uses **Provisional answer**. A new question takes the next number and
goes after the last numbered one, before "Not modelled yet".

A question product has answered stays in `spec/questions.md`, with its
number: the answer and the date it was given are added to it, and the
rest is kept (D267 (ac)). The answer reaches the model through a change
file, like any other request.

## 6. The commands

| Command | What it does | In the workflow |
| --- | --- | --- |
| `hex test` | runs every test, and each `verify...` function as a test that fails on a problem, under the shortest trace `verify` printed; `-update` rewrites goldens, `-release` builds with LLVM | after every change to a model, and in CI; in a wired project it runs the `Formal.follow` gate too (`wire.md` section 3) |
| `hex verify [Module...]` | runs only the `verify...` functions and writes each spec page as Markdown: bounds, rules, witnesses, problems, table, diagram, views; status 1 when a report has a problem | the page a product person reads; its diff is what a change file is compared with |
| `hex verify --json` | the same as one JSON document (`version: 1`), the same each time | for programs and skills; the mutation script reads this, not the text of `hex test` |
| `DEPTH=12 hex test -release -run <verify...>` | the green check, at that depth; `DEPTH=all` drops `~maxDepth`; `SYMMETRY=1` turns `~symmetry` on when the check reads it | a deeper run of the check that already passes (section 2, Bounds) |
| `hex test -cover -run verify` | the share of each function's statements the model checks ran; `-coverprofile c.out` lists the blocks | after a model passes, to find the branches of `step` its world never enters (section 2, Bounds) |
| `node mutants.mjs <file.hex>` | one mutant of a tagged `step` at a time, judged from `hex verify --json` | when the rules of that `step` pass (`model.md` section 3); the script is `mutants.mjs` beside this file |
| `hex verify --html <folder>` | writes `index.html` and one self-contained file per model check: the spec page as HTML, and the graph the run stored, so a link opens a stored state with no server and no call of `step`. A world of more than 35,000 stored states gets the page without the graph | to send a small model to someone, or to read it with no program running |
| `hex verify --play` | serves a player on `http://127.0.0.1:4173`: click through the model with the real `step`, as a tree of steps with what each state accepts (rejections and their errors on the Map tab); the trace is in the URL. With `~screen` on `App`, `/` opens on the app's screens, each a link to its module's model | to show a trace or a question to someone, or to explore |
| `hex db generate` | compares each schema with its `snapshot.json` and writes the next migration in `migrations/<name>/`; `--check` fails when a schema changed and no migration says so | in `wire`, and whenever a change adds a column |

The line each check prints is the honest summary; keep it in what you
report:

```text
Formal.verify checked every reachable state, 12 states and 672 steps, at most 5 deep: 11 rules hold, 5 witnesses reached
Formal.follow sent 724 sequences (6137 steps) and probed 1272 states with 79698 rejected actions: the system did what the model says
```
