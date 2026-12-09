# Step `wire`: a model meets routes, storage and clients

Connect the root model `App` to the rest of a program: the clients that
run its effects, the tables it is saved in, and the routes that send it
actions; then prove with a gate test, `Formal.follow`, that the program
does what `App.step` says. The layout is in `reference.md` section 1, the
shape of a model in section 2. The worked example is
`examples/formal/order/` (`order/src/shell/Routes.test.hex` is its gate).

**When:**

- **(1) A model whose checks pass needs to run.** This file, in order.
- **(2) A wired model changes.** The gate is a test, so `hex test` in
  `apply` runs it. A change that adds an action, a field, an effect or a
  module also does the items of section 2 it touches (a door or "no
  door", a column and a migration, an accessor and `restore`, a client
  function), inside `apply`, and section 4 for what it added.

**Before starting:** `hex test` passes, as hard rule 6 asks of `change`
and `apply`: a gate built on a red model checks nothing. The root is
`App`; a project with one module and no `App` gets one first through
`change` (an `## App (new)` section, written with `model`), because who
acts is computed there and a handler must not compute it. Every effect
carries its target (`Charge(order, amount)`); one that does not goes
through `change` first, or the shell adds what the model never saw.

## 1. The rule of the shell

**A handler decides nothing `step` decides.** It reads a request, builds
one `App.action` that says where it came from (the session of its cookie,
the provider's webhook, the system's clock), and passes it to `apply`. No
status is written, no permission checked and no effect chosen outside
`step`. Why: the rules were checked on `step` alone; a decision made in a
handler is one no rule ever saw, and the spec page no longer describes the
program.

In review, a handler breaks the rule when it names a status or error
constructor of the domain, calls `restore` or an accessor, or answers
before `apply` has run `step`. Parsing errors (a form without `member`, a
webhook with an unknown event) are the shell's own: a 400 before any
action exists.

## 2. Write, in this order

Run `hex fmt` after each edit and `hex test` after each item.

1. **Layout.** Move the models into `src/domain/` (`git mv`): modules are
   named by file, not folder, so no code changes. Check: the same summary
   lines as before.
2. **The world, `pub`.** In `App.test.hex`: `pub let` for the `~init`
   value, `actions`, the wrapped step, `forget` (the `~canon`) and
   `views`, and `pub type checked` (`reference.md` section 2, "The world
   is public"). The gate reads them as `App.actions`; only test files see
   them.
3. **Clients**, one per outside service, in `src/clients/`: a record of
   functions, `pub type t = {run: Order.effect => unit}`, with `real` (it
   may only `Log.info` until the service exists) and `recording(asked:
   Shared.t<array<Order.effect>>)`, which appends each request to `asked`.
   The shell is given one in a config record, so the gate can pass the
   fake and read what it was asked. A client that needs what the model
   does not hold (an address, looked up by the id its effect carries)
   takes that lookup as a client of its own (`Mail.through(accounts)`).
   The gate sees the effect only, so the lookup gets a test of its own.
4. **Tables** in `src/shell/Tables.hex`: one `@deriving(Query.Table)`
   record per module, `@name("orders")`, `@primary` on the key, and
   `pub let schema = Sqlite.schema("app", [...])`. A status without
   payload is a column as it is; a variant with a payload cannot be a
   column (D179), so it is split into optional columns, with a doc comment
   that says exactly one is set. Never `@deriving(Json)` on an opaque type
   to store it: it opens the type to every module. Then `hex db generate`
   writes `migrations/app/`; `hex db generate --check` must pass.
5. **Reading a state back.** In each domain module, an accessor per field
   storage needs and one `restore` whose doc comment says only storage
   calls it; `App`'s `make` from its parts, and accessors for them. They
   change no fact, so no change file: check that `hex test` passes and
   `git status --short` lists nothing under `testdata/`. Then
   `src/shell/Store.hex`: `load(db)` and `save(db, app)`, using those and
   nothing else, and `memory(app)` (a `sqlite::memory:` database,
   migrated, holding `app`) for the gate. A row that is no state (two
   owners, none) is `Error(Sql.Decode(...))`, never a guess.
6. **Routes** in `src/shell/Routes.hex`: a `@deriving(Http.Route)` type
   with one constructor per door, and a handler per door that only builds
   the action (section 1). An action of the world with no door (a
   browser cannot `Ship`) is listed in the report; the gate checks that
   the model rejects it.
   - **A door that creates** (a new order, a new ticket) sends an action
     like any other, `Open(id, ...)`. The id is in the action, because a
     draw is data (hard rule 4): `step` rejects an id that exists, and
     the world lists as many `Open` actions as it needs machines. In the
     shell the id comes from a function of the config record (`nextId:
     () => int`; in `main`, one more than the highest id stored). The
     gate's config hands out the id its action names: `~send` sets it
     before the request. Two requests at once may draw the same id, and
     `step` rejects the second: a limit to report. A model with no such
     action (`order`) has no door that creates; adding one is a change,
     through `change`.
   - **A route that only reads** sends no action and saves nothing. It
     loads `App` and answers from a pure function of the domain,
     `App.listFor(app, cookies)`, which takes what the request carries,
     as `step` does, and returns plain rows (`{id: int, status:
     string}`), so the handler computes no actor and names no status.
     What an actor may see is decided there, with a rule or tests in
     the domain, and it is an Add item of a change file like any other
     function a rule reads. Who may see what is policy: without a
     source it is a question (hard rule 1). The gate sends actions only,
     so it does not follow these routes; give each a test through
     `Http.test`, and say so in the report.
7. **One `apply`** that every handler calls: load, `App.step` and save in
   one `Sql.transaction`; then the effects, through the client; then the
   answer. Effects run after the commit, so none runs for a state that was
   rolled back (`order/src/shell/Routes.hex`).
8. **The error mapping**: `pub let status = (e: App.error): int`, one
   `switch` over every constructor, no `_`, so a new error stops the
   compiler until its status is chosen. The answer to a rejection is that
   status and the error as `Show` writes it.
9. **`main`**: `Sqlite.connect`, `Query.migrate(Tables.schema)`, then
   `Http.serve(Routes.router({db, payments: Payments.real}), ~port=...)`.

The whole `App` is loaded and saved in one transaction per request. That
is a limit of this step, fine for a small app, not a rule: a bigger one
loads what the action touches, and the gate checks that the same way.

## 3. The gate

In `src/shell/Routes.test.hex`, not in a domain test file: a domain file
that names a shell module makes a cycle, which the compiler refuses.

- **The observation** is one record compared with `==`: `answer` (status
  and body), `saved` (`Store.load` of the database after the request) and
  `asked` (what the fake client was asked, emptied after each read).
- **`~start`** makes a fresh system: `Store.memory(App.start())`, a new
  `Shared.make([])`, and `Routes.router` over both.
- **`~send`** builds the request a door makes of the action
  (`Http.Request.post(Http.href(route), ~headers=[...])`), runs it with
  `Http.test`, and returns the observation; `None` for an action with no
  door. `None` is a difference when the model accepts the action, and
  not one when it rejects it.
- **`~expect`** says what the model wants: `Ok((next, effects))` is
  `(200, "accepted")`, `next` and `effects`; `Error(e)` is
  `Routes.status(e)` with the error as `Show` writes it, the state
  before, and nothing asked. The answer to an accepted action may be
  anything that depends on the outcome alone (a 303 back to the page);
  `~expect` then says the same.
- **The test** builds the report from `App`'s public world, with no
  rules (they change no state reached), and counts the differences:

```hex
let testTheShellFollowsTheModel = () => {
  let report = Formal.verify(
    ~init=(App.start(), []),
    ~actions=App.actions,
    ~step=App.formalStep,
    ~canon=App.forget,
    ~views=App.views,
  )
  Test.equal(
    Formal.follow(report, ~start=startSystem, ~send, ~expect)->Array.length,
    0,
  )
}
```

It prints its report's line and its own (counts from the sketch `order`
was built from):

```text
Formal.verify checked every reachable state, 3064 states and 208352 steps, at most 14 deep: no rules, no witnesses
Formal.follow sent 693 sequences (5855 steps) and probed 1256 states with 78931 rejected actions: the system did what the model says
```

Hard rule 3 holds for `follow` as for `verify`: quote both lines. The
gate checked the states its report reached, in the model's small world,
through one fake client and a database in memory; never write "the shell
is correct" alone. A difference is printed as the steps before it, then
`step n:` or `probe:` (an action the model rejects there), then where the
two sides differ, model first (`model → system:
saved.orders[1].refunded: 100 → 0`, or `asked: - Charge(1, 100)`); then
both sides whole.

## 4. The gate's own check

A gate that fails on no bug checks nothing. Seed one bug of each kind,
saving and restoring the file as `model.md` section 3 does, and see the
test fail on each:

1. storage drops a field (`save` writes `refunded: 0`);
2. a handler goes around `step` (`Logout` answers "accepted" without
   it); one that does right wherever the model accepts is caught only by
   the probes, the actions the model rejects;
3. an effect is not run (`apply` skips the client).

Restore each (`cmp` prints nothing, `hex test` passes). A seeded bug the
gate does not catch means the observation misses something: fix the gate,
not the bug list. A bug in the error mapping is not caught when
`~expect` calls `Routes.status`, as it should (one mapping): that
`switch` is checked by reading it, and the report says so.

## 5. A difference later

The model is the source; the shell is what is fixed, never `step`, a
rule or the world to make the gate pass, unless a change file says so.
In `apply`, a difference after the model changed is the shell not yet
following it: fix the shell inside that change. Read the difference as
`counterexample.md` section 2 reads a trace: when the model's side is
what a source says, fix the shell; when the model's side has no source,
or the shell's side is what product asked for, it is a question or a
change file, as there. A difference that changes a fact of the page goes
through `change`.

## 6. Do not

- Decide in a handler (section 1), or call `restore` outside `Store`.
- Weaken the gate: drop a field of the observation, return `None` for an
  action that has a door, or shrink the report's world (hard rule 2).
- Store an opaque type as JSON, or a state the model never makes.

Limits of this step, to name in the report when they apply:

- routes that only read (section 2, item 6) are not followed by the
  gate, and the worked example has neither one nor a door that creates;
- signed cookies and webhook signatures are not checked;
- a client that fails or must be retried, and an effect lost when the
  process stops between the commit and the client;
- two requests at once (the gate sends one at a time);
- the error mapping (section 4) and the real client (only the fake is
  followed).

## 7. Report

- The summary lines of the `verify...` checks and of the gate, as printed.
- The doors, as route and action; the actions with no door.
- The seeded bugs, each with the gate's summary line (`... : 192 of 693
  sequences differ`) and its first difference.
- The limits of section 6 that apply.
- What was not done.
