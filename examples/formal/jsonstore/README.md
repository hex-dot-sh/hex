# JsonStore: a JSON log service, checked with `Formal`

JsonStore is a SaaS for logging JSON: a user creates collections, logs
free-form JSON entries with a timestamp into a collection, from a browser
or with an API key, and reads a summary of each collection (how many
entries, how many errors, the first and the last time, the slowest). Old
entries are swept. The free plan allows one collection, the paid plan two.

The model is split as the app would be, each module with its own `step`
and its own small world in its test file, and `App` as the root reducer
(stdlib §7, "Formal models"):

| Module | State | Actions |
| --- | --- | --- |
| `Session` | a browser's session: `Anonymous` or `LoggedIn(user)` | `Login(user)`, `Logout` |
| `ApiKey` | live keys and their owners, and the tokens revoked | `Issue(user, token)`, `Revoke(user, token)` |
| `Billing` | who pays | `Upgrade(user)`, `Downgrade(user)` |
| `Trail` | the clock, collections, their entries and summaries | `Create`, `Delete`, `Log`, `Tick`, `Sweep`, each with its user |
| `App` | all four | where an action came from: `Browser(session, request)`, `Key(token, request)`, `Tick`, `Sweep` |

The state and action variants (`Session.status`, `Billing.plan`, each
module's `action`, and `App`'s `action` and `request`) are marked
`@noWildcard` (reference §6): outside the test files, a `switch` over them
names every constructor instead of `_`, so a new request or action must
be decided wherever one is matched.

`App.step` computes the user from the browser's session or the key's
owner; nobody sends "I am user 1". Modules do not read each other: `App`
gives `Trail.step` the limit of each user's plan as a parameter
(`Billing.maxCollections`), and decides what a key may do (log entries,
nothing else). A key's token is drawn by the outer layer and comes in with
`IssueKey`, so that `step` draws nothing.

## Rules, worlds and numbers

Numbers from `hex test` in a debug build on an M-series Mac; the whole
package, compile included, takes about 5 seconds, of which about 1.2 are
the tests.

| Where | World | Size | Rules |
| --- | --- | --- | --- |
| `Session` | one browser, users 1 and 2 | 3 states, 9 steps | 2 per step, 1 witness, 1 can-still-reach |
| `ApiKey` | users 1 and 2, tokens `k1` and `k2` | 16 states, 128 steps | 1 always, 4 per step, 1 witness, 1 can-still-reach |
| `Billing` | users 1 and 2 | 4 states, 16 steps | 1 always, 1 per step, 1 witness, 1 can-still-reach |
| `Trail` | users 1 and 2, one collection name each, timestamps 0 to 2, three kinds of JSON, one collection per user; the clock runs to 3 (`~within`) | 19,060 states, 466,224 steps, 9 deep | 5 always, 4 per step, 2 witnesses |
| `Trail`, clock stopped | as above, from the clock at 2, without `Tick` | 8,464 states, 363,952 steps | 1 can-still-reach |
| `App` | one browser where user 1 or 2 logs in, one key token, collection names `a` and `b`, one kind of entry at time 0, no clock | 6,144 states, 184,320 steps, 20 deep | 1 always, 5 per step, 2 witnesses, 1 can-still-reach |

The rules, in short:

- `Trail`: the summary always matches the entries; nothing comes from the
  future; a collection holds at most its quota (2 entries) and a user at
  most their collections; a user reads only their own summaries; a
  stranger learns nothing (every answer about another user's collection is
  `NotYours`, whether it exists or not); a user changes only their own
  collections; any JSON is taken; a sweep keeps exactly what is fresh; a
  summary can show errors and the slowest, and a collection can fill up; a
  user can always remove their data.
- `App`: an API key only logs entries, and only as its owner; a logged-out
  browser can only log in; a collection is created only within the plan;
  a stranger learns nothing, from a browser or with a key; nobody has more
  collections than the paid plan allows; a paid user can have two
  collections, and a key can log an entry; everyone can go back to the
  free plan.
- `ApiKey`: a revoked key is dead and its token never comes back; a key
  never changes owner; only its owner revokes it, and a stranger cannot
  tell a key exists; every key can still be revoked.
- `Billing` and `Session`: small rules that their state is what it claims.

**What "can still reach" shows here.** In `Trail`'s first world the clock
is cut by `~within`, and a state at the cut is not expanded, so it counts as
able to reach anything: every state can tick into one, and the rule would
pass whatever the model did. So "a user can always remove their data" is
checked in a world of its own with no cut: the clock already at 2 and
stopped. There, and in `App` (no clock), every state is expanded, and the
rule shows that from every reachable state the goal can be reached in some
number of steps; not that anyone takes them.

`Trail`'s worlds stop at 50,000 states (`~maxStates`): a wrong summary
makes states that should be one look different, and the run then fails in
two seconds instead of exploring a million states.

## The three bugs the sketch found

The first version of this model had three bugs, each found by a rule with
a short trace. Each is now a test that it stays fixed (`Trail.test.hex`),
and putting it back fails `hex test` with the trace:

1. **Entries out of time order** (`testEntriesOutOfTimeOrder`). The summary
   took the first and last time from the order entries came in. Rule "the
   summary matches the entries", after 4 steps: `Tick`, `Create(1, "app")`,
   `Log(1, {owner: 1, name: "app"}, 1, ...)`, `Log(1, {owner: 1, name:
   "app"}, 0, ...)`.
2. **The summary goes stale after a sweep** (`testTheSummaryAfterASweep`).
   `Sweep` dropped entries but kept their summary. Same rule, after 5
   steps: `Tick`, `Tick`, `Create(1, "app")`, `Log(1, {owner: 1, name:
   "app"}, 0, ...)`, `Sweep`.
3. **Another user learns which collections exist**
   (`testStrangersLearnNothing`). `Delete` looked the collection up before
   checking who asked, so a stranger got `NoSuchCollection` for one that
   does not exist and `NotYours` for one that does. Rule "a stranger learns
   nothing", by step 1: `Delete(1, {owner: 2, name: "app"})`; in `App`, by
   step 2: `Browser("b1", Login(1))`, `Browser("b1",
   DeleteCollection({owner: 2, name: "a"}))`.

## Running it

```sh
hex test                 # Cranelift
hex test -release        # LLVM
hex test -update         # write the golden files again after a change
```

Each world is checked by a `verify...` function of its test file
(`verifyRulesHold` in `Trail.test.hex`, say), which returns the report of
`Formal.verify`; `hex test` fails it when a rule is broken, under the
shortest trace to it that `verify` printed. The world of `Trail` with the
clock stopped is set up with `Formal.replay`, so it stays a test that
checks its report with `Test.equal(Formal.problems(report), [])`.

`src/testdata/Billing.spec.golden` is the spec page of `Billing` as user 1
sees it, and `Billing.user1.golden` the table of user 1's actions only
(`Formal.table` with `~only`).

## hex verify

```sh
hex verify               # the page of each model check, as Markdown
hex verify Billing       # only that of Billing.test.hex
hex verify --json        # the same as one JSON document, for programs
```

`hex verify` runs the five `verify...` functions and nothing else, and
writes the page `Formal.page` writes for each, in the order of the test
files. `Billing` and `Session` give `Formal.verify` a `~title` and a
`~status`, so their pages have the table and the diagram (the page of
`Billing` is `Billing.spec.golden`); the others have their rules and bounds,
under the module and the function's name (`Trail: verifyRulesHold`).
`App` gives `~views`, so its page also has a table and a diagram for the
browser (`browser b1`: who is logged in), the API key (`key k1`:
`Unissued`, whose it is, or `Revoked`) and each user's plan. The
exit status is 1 when a rule is broken, so it can be a gate as `hex test`
is.

## Playing the model

```sh
hex verify --play        # then open http://127.0.0.1:4173
hex verify --play Trail  # only the trail
```

`hex verify --play` computes the five reports once, then serves a page
for each model on 127.0.0.1 until Ctrl-C. A side bar lists the models by
module, and `/` has the numbers of every report and a card per model. A
model's page has four tabs: Play shows the trace as a strip of steps,
the state, what the last step changed, and every action grouped by
constructor, each tried with the real `step`: the accepted ones are
links, the rejected ones show their error. Problems has each problem and
witness with its trace, Rules each rule of `~always` and `~moves` and
whether it holds there, and Map the tables and diagrams. The trace and
the tab are in the URL (`/verifyRulesHold?t=0.2&tab=rules`, positions
in `~actions`), so a link can be shared. The player is not bound by
`~within`: one can go on past the world `verify` checked, and the page
says when a state is outside it. `App` shows the status of each of its
views under the state and a small diagram for each on Play, and on Map
a panel for each side by side, with its own table and diagram.

## Still a question

See [spec/questions.md](spec/questions.md): what a downgrade does to
collections over the free plan's limit, and whether the quota counts the entries kept or the
entries logged. Each has a test that says what the model does now, which is
not a decision.
