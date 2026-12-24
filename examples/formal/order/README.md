# Order: a shop's orders, checked with `Formal`

A model of a small shop: a guest fills a cart, logs in to pay, the payment
provider answers, an admin ships, and money taken by mistake goes back. The
model is the code that would run in production (one `step` per module);
its product rules are plain functions, and `Formal.verify` tries every
action in every state a small world can reach and checks each rule there
(stdlib §7, "Formal models").

The model is wired to a program as well: a payments client, SQLite
storage and typed routes, and a gate test checks the handlers against the
model with `Formal.follow`.

## Layout

```text
hex.toml
migrations/app/        the SQLite schema, written by `hex db generate`
spec/
  archive/             the four change files, applied
  questions.md         what product has not decided
src/
  main.hex             the server: `app.db`, the provider that only logs
  domain/              the model, pure: Actor, Session, Order, App,
                       their .test.hex files and testdata/
  clients/Payments.hex the payment provider, as a value the shell is given
  shell/               Tables, Store, Routes, and the gate Routes.test.hex
```

The domain names neither `clients/` nor `shell/`; the shell names both.
Folders are not namespaces (a module is its file's name), so moving a
file between them changes no code.

## The model

| Module | State | Actions | Checked in |
| --- | --- | --- | --- |
| `Actor` | who acts: `Guest(session)`, `Member(id)`, `Admin`, `System`, `Provider` | | |
| `Session` | a browser's session: `Anonymous` or `LoggedIn(member)` | `Login(member)`, `Logout` | `Session.test.hex` |
| `Order` | one order: id, owner, status, total, the charge running, money taken and paid back | `Checkout`, `Cancel`, `Expire`, `Ship`, `PaymentConfirmed`, `PaymentFailed`, `RefundDone`, `Claim`, each with who does it | `Order.test.hex` |
| `App` | every session and every order | where an action came from: `Browser(session, request)`, `System(request)`, `Provider(request)` | `App.test.hex` |

The status and action variants of each module, and `App`'s `action`,
`request` and `orderRequest`, are marked `@noWildcard` (reference §6): no
`switch` over them outside the test files may hide constructors behind
`_`, so a new status or action must be decided wherever they are matched.
`Actor.t` and the error types are not marked; `Checkout(_)` in `step`
leaves the actor to `allowed`, which names every actor.

`App` is the root reducer: its `step` computes the actor from the session
(nobody sends "I am member 7"), passes each request on to `Session.step` or
`Order.step`, and handles what crosses the two: at login, the session's
orders are handed to the member (`Claim`). `Claim` cannot be sent from
outside: `App`'s requests have no such thing.

`Order.step` returns its effects (`Charge(1, 100)`, `PayBack(1, 100)`: the
order's id, then the amount) instead of running them. `Formal` knows no effects, so the state it checks is the pair
(order, effects of the last step), and `~canon` forgets the effects so that
one order is one state; the rule "one charge at a time" is a rule about
steps, which see what `step` returned.

## The rules and the worlds

| Where | World | Size | Rules |
| --- | --- | --- | --- |
| `Session` | one browser, members 1 and 2 | 3 states, 9 steps | 1 always, 1 per step, 1 witness, 1 can-still-reach |
| `Order` | one order of 100 in guest session `s1`'s cart; each action by `Guest("s1")`, `Guest("s2")`, `Member(1)`, `Member(2)`, `Admin`, `System`, `Provider`; `Claim` to member 1 | 12 states, 672 steps, 5 deep | 2 always, 7 per step, 5 witnesses, 2 can-still-reach |
| `App` | browsers `s1` and `s2`, each with a guest cart of 100; members 7 and 8 may log in from either; every request from each browser, the system and the provider | 3,064 states, 208,352 steps, 14 deep | 2 always, 1 per step, 1 witness, 1 can-still-reach |

Every world is finite, so each run checks every reachable state; none needs
`~within` or `~maxDepth`. A world too big for that is checked with
`Formal.sample` instead: random runs from a fixed seed, the same rules, and
each broken rule's trace shrunk before it is printed. With its defaults
(1000 runs of up to 50 steps, seed 0), `App` meets 1,966 of its 3,064
states; its report says it is a sample, never that every state was checked.

In `Order`, of each kind:

- **always:** money taken has a purpose (paid, shipped, or on its way back);
  money stays in bounds;
- **per step:** the provider's news is never refused while its charge or
  refund runs; one charge at a time; a guest touches only their own
  order, and never checks out; a member touches only their own order; only
  an admin ships;
- **can happen:** an order can be shipped, cancelled, and money taken by
  mistake can come back; and a step: a late confirmation is paid back;
- **can still reach:** from every state, an order can still end (shipped,
  paid back, or closed with no charge running), and the money can still
  settle (none held: none taken, paid back, or the goods shipped).

In `App`: a session that logged in owns no guest order; a member has at
most one open order; a login touches only its own orders; a guest's cart
can be paid after login; and every open order can still be closed.

The can-still-reach rules show that no state is a dead end *in these
worlds*: in `App` there is no admin, so "can still be closed" counts a paid
order as closed. They do not show that it gets there: a step that is never
taken (the provider never answers) is outside what `Formal` checks.

## The shell

`shell/Routes.hex` has one route for each door into the app: a browser's
login, logout, checkout and cancel (in the session named by the cookie
`session`), the provider's webhook, and the system's clock for `Expire`.
A handler builds an `App.action` from the request and does the same four
things for every door: loads the whole app in a transaction
(`Store.load`), calls `App.step`, saves what it returned (`Store.save`),
and then runs the effects through the client (`Payments.run(effect)`, which
needs nothing but the effect, because it says which order it is about) and
answers. The answer's status for a rejection is one `switch` over
`App.error` (`Routes.status`). Nothing here decides what `App.step`
decides; a door only offers some of its actions: there are none for `Ship`
or `Claim`.

`shell/Store.hex` is option (a) of storage: the app is read whole and
written whole, with the accessors of the domain (`Order.total`, `App.orders`,
...) on the way out and `Order.restore`, `Session.restore` and `App.make` on
the way in. `restore` is a third way to make a state, beside `make` and
`step`, and what `Formal.verify` checked does not cover it; its doc comment
says that only storage calls it, and the gate covers it. The tables are in
`shell/Tables.hex`; their migration is in `migrations/app/`.

## The gate

`shell/Routes.test.hex` runs `testTheShellFollowsTheModel`. It takes the
world of `App.test.hex` (`App.start`, `App.actions`, which are public for
this), and `Formal.follow` walks every sequence of actions the model can
take in it. For each step it sends the action as a request to the real
router, over a SQLite database in memory and a provider that records what
it is asked, and compares, by `==`, what the model says with what the
system shows:

- the answer: status and body (`200 accepted`, or the status of the
  rejection and its name);
- the state saved, read back through `Store.load`, against the state
  `App.step` returned (or the one before, when it rejected);
- what the provider was asked, against the effects `App.step` returned.

An action the shell has no door for must be one the model rejects. The
sequences hold only accepted steps, so a handler that goes around `App.step`
would pass them; `Formal.follow` therefore also *probes*: in each state no
earlier sequence probed, it sends every action of the world that the model
rejects there, which must be refused the same way and change nothing. It
prints one line, as `Formal.verify` does:

```text
Formal.follow sent 693 sequences (5855 steps) and probed 1256 states with 78931 rejected actions: the system did what the model says
```

and the test fails when a sequence differs, after printing the two
shortest differences with the steps before them. A handler that writes
`Cancelled` itself instead of calling `App.step` fails here, at a probe of
the very first state: another browser's `Cancel`, which the model refuses
(`NotAllowed`), is accepted. The gate checks the shell against the model in this
small world, as `Formal.verify` checks the rules: not for every size.

## Running it

```sh
hex test                 # Cranelift, about 6 s of tests, the gate most of it
hex test -release        # LLVM
hex test -update         # write the golden files again after a change
```

Each `Formal.verify` prints one line, for instance:

```text
Formal.verify checked every reachable state, 12 states and 672 steps, at most 5 deep: 11 rules hold, 5 witnesses reached
Formal.verify checked every reachable state, 3064 states and 208352 steps, at most 14 deep: 4 rules hold, 1 witness reached
```

The gate runs a `Formal.verify` with no rules of its own to get the
reachable states, so it prints `no rules, no witnesses` once.

Each world is checked by a `verify...` function of its test file
(`verifyRulesHoldInEveryReachableOrder`, say), which returns the report of
`Formal.verify`; `hex test` fails it when a rule is broken, under the
shortest trace to it that `verify` printed.

## The spec page

`src/domain/testdata/Order.spec.golden` is the page `Formal.page` writes, kept by
`Test.golden`, so that a change to the model shows in the diff:

- the line above, with the bounds;
- each rule and whether it holds, each witness and whether it was reached;
- the table: a row per status, a column per action, and in each cell what
  happened, accepted first (`to AwaitingPayment`), then each rejection
  (`rejected: LoginRequired, NotAllowed`). Two outcomes in a cell mean the
  status alone does not decide the action;
- the diagram (Mermaid);
- then one table per kind of actor (`Formal.table` with `~only`), which
  reads better than the one table where almost every cell says
  `NotAllowed`: the Provider's table, say, shows only the provider's news.

`src/domain/testdata/Order.diagram.golden` is the diagram with who does each step,
for a Mermaid viewer.

## hex verify

```sh
hex verify               # the page of each model check, as Markdown
hex verify Order         # only those of Order.test.hex
hex verify --json        # the same as one JSON document, for programs
```

`hex verify` runs the three `verify...` functions and nothing else, and
writes the page `Formal.page` writes for each, in the order of the test
files: `App`, `Order`, `Session`. `Order` and `Session` give
`Formal.verify` a `~title` and a `~status`, so their pages have the table
and the diagram. `App`, whose two orders and two sessions have no one
status, gives `~views` instead, one for each order (`order 1`, its status)
and one for each session (`session s1`: `Anonymous`, `Member7` or
`Member8`), so its page, under the title
`App: verifyRulesHoldInEveryReachableApp`, has a table and a diagram for
each. A view draws only the steps that change its status: the other
machine's steps leave it as it was. Its columns are named by the
constructors of the action, so `Browser("s1", OnOrder(1, Checkout))` is
the column `Browser OnOrder Checkout`, and a column no step of which moves
the view is left out: the table of `session s1` has only `Browser
InSession Login` and `Browser InSession Logout`. The exit status is 1 when
a rule is broken, so it can be a gate as `hex test` is.

## Playing the model

```sh
hex verify --play        # then open http://127.0.0.1:4173
hex verify --play Order  # only the order
```

`hex verify --play` computes the three reports once, then serves a page
for each model on 127.0.0.1 until Ctrl-C. A side bar lists the models by
module, and `/` has the numbers of every report and a card per model. A
model's page has four tabs. Play shows the trace as a strip of numbered
steps, the state (for `Order`, its status and each field of the order)
with what the last step changed, and all 56 actions grouped by
constructor, each tried with the real `step`: the accepted ones are
links, the rejected ones show their error (`NotAllowed`,
`AlreadyCheckedOut`). The trace is in the URL, so
`/verifyRulesHoldInEveryReachableOrder?t=49.2.34` is a guest who claims
the order as member 1, checks out, and has the payment confirmed; click
a step of the trace to go back there and try another action. Problems
has each problem and witness with its trace, Rules each rule of
`~always` and `~moves` and whether it holds there, and Map the tables
and diagrams; the tab is in the URL too (`&tab=rules`).

`Order` and `Session` show their diagram beside the state on Play, and
their table and diagram on Map, which follow along: the row of the
current status is marked, and in it a status is a link that takes the
move. `App` shows the status of each order and session under its state,
a small diagram for each of them on Play, and on Map a panel for each
side by side, with its own table and diagram.

## Still a question

See [spec/questions.md](spec/questions.md): what happens when a member
logs in from a second browser with a cart in it. `App` has a provisional answer so that
the rules hold, marked `PROVISIONAL` in `domain/App.hex` and
`domain/App.test.hex`; it is not a decision.

`spec/archive/` holds the four changes made to the model so far, each
applied: the first two with the trace that led to them, the third (an
effect says which order it is about, and an order knows its own id) from a
request, and the fourth (`App`'s order requests listed by their type with
`Formal.values`, the same world) from a new function of `Formal`.
