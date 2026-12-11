# Step `counterexample`: a check reports a problem

A `verify...` check fails in `hex test`, or `hex verify` exits 1. Find
out what the trace shows, decide by sources whether it is a bug in `step`
or a question for product, and do only what that allows. **This step
never edits a rule, a witness, an Example, a bound or a golden**;
`hex test -update` belongs to `apply` section 6 only.

## 1. Reproduce and read

1. Run `hex test`, then `hex verify <Module>` for the module of the
   failing check: the module of its test file (a check in
   `Order.test.hex` is `Order`'s). Quote the summary line with its bounds
   (hard rule 3). One `hex test` can print the same problem several
   times, once per test that runs the check: it is one problem.
   A check that fails on `Test.equal` or panics outside `Formal.verify`
   has no page: that is an ordinary test failure, not this step.
2. A `Test.golden` failure beside a broken rule follows from it (the
   page carries the rule's result): not a second problem, never answered
   with `-update` here, and it must pass again after the fix; if it
   still fails then, a fact changed (section 3, item 3).
3. Take each problem as printed. A trace of `verify` is a shortest one
   (the search is breadth first); a trace of `Formal.sample` was made
   short by dropping steps, and is not promised shortest. Each line is a
   numbered action and what it changed (`.0.status: Cart →
   AwaitingPayment`); for a step problem the last line says what `step`
   returned (its changes, `rejected: <error>`, or `panicked`); then
   `state before it:` and a `replay:` call.
4. To stand at a step: `hex verify --play <Module>`, open the model's
   Problems tab (`/<function>?tab=problems`); each problem links to its
   trace and to each step of it (`?t=49.2.9&at=2`: positions in
   `~actions` from 0, and how many steps were taken). The Play tab shows
   the trace as a tree of steps, each with the actions `step` accepts
   there, to branch off; the Map tab lists every action of that state
   with the error of each one rejected. Stop the server when done
   (Ctrl-C, or kill the process listening on its port).
5. A report names the rule that is false, not the part of it that is.
   To see the part, paste the `replay:` call into a test of the same
   test file and compare the two sides of the rule with `Test.equal`,
   which prints both:

   ```hex
   let testWhatDiffers = () => {
     let replayed = Formal.replay(~init, ~step, ~actions=[Tick, Sweep])
     let Ok(c) = replayed else {
       return Test.fatal(`the trace is rejected: ${replayed}`)
     }
     Test.equal(c.summary, summarize(c.entries))
   }
   ```

   Run it alone (`hex test -run testWhatDiffers`). For a rule of
   `~moves` the trace ends before the step: call `step` on the state
   replayed with the last action, and compare what the rule compares.
   Delete the test once the problem is classified, unless it is the
   example of the fix (`apply.md`).

What a report can carry (stdlib section 7, `Formal.kind`):

| Kind | Means |
| --- | --- |
| `Always` | a rule of `~always` is false in the last state of the trace |
| `Move` | a rule of `~moves` is false for the last step, accepted or rejected |
| `AlwaysReach` | from the last state of the trace, no state where the rule holds can be reached: a dead end |
| `Reach` | no reached state makes the witness true: the situation never happens in this world |
| `ReachMove` | no step tried makes the witness true |
| `Panic` | `step`, a rule, `~within`, `~canon` or `~symmetry` panicked (the problem's rule says which), with the trace to it |
| `Symmetry` | `~symmetry` gave one key to two states that a rule, `step`, `~within`, `~status` or a view tells apart; it shows the state merged, with its trace, and the state stored for its key |
| `TooManyStates` | the run needed more than `~maxStates` states; it says to which depth every state was checked |
| `Expected` | a pair of `~expect` (a bug matrix) did not match: the rule holds, or broke at another length; the message gives the expectation, then what was found |
| `NeverAccepted` | `step` accepted this action constructor in no state: a guard too strict, a world too small, or an action no state should accept, which then goes in `~neverAccepted` (an action only a planted bug accepts, say) |

Not problems, but read them: the warning of a sample for actions it never
saw accepted; a run that is not complete ("every state up to
n steps", or a sample); a world cut by `~within`, under which
`~alwaysReach` passes too easily (`reference.md` section 2, Bounds).
A `TooManyStates` after a change is often a bug that makes equal states
look different (`reference.md` section 3); never answer it with
`~maxDepth`, which checks fewer states.

## 2. Classify by sources

Look at the last step of the trace (for `Always`, the step into the
state) and ask what it should do. Answer only from a **source**:
something product agreed to or the project states: a change file in
`spec/changes/` or `spec/archive/`; an answered question in
`spec/questions.md`; an Example test; another rule with its doc comment;
the committed spec page (the goldens as in git); a doc comment on a
type, or a comment on a field or constructor. "It is obviously wrong" is
not a source. The broken rule is one only when it leaves `step` a single
thing to do; most say what must not happen, not what `step` should do
instead.

- **(a) Bug in `step`.** A source says what the last step should do,
  and `step` does otherwise. Fix `step`, nothing else, and cite the
  source. Example: JsonStore's `Sweep` dropped entries but kept their
  summary; the rule "the summary matches the entries" allows only one
  summary, so `Sweep` must recompute it.
- **(b) The rule and a source disagree.** `step` does what a source says
  (a change file whose items are in the code, wherever the file lies),
  and the rule says otherwise. Which one
  wins is a question for product (section 4), never an edit of the rule
  here (hard rule 2). Example: an applied change lets a member cancel a
  paid order, and a rule says a paid order only ships.
- **(c) Nobody decided.** No source covers the last step: a question.
  Example: the trace behind `order` change 001 (Checkout, Cancel, then
  `PaymentConfirmed` rejected: money taken and recorded nowhere) had no
  source, and became change 001. Questions 1 and 2 of
  `order/spec/questions.md` came from traces the same way.
- **(d) The world.** The trace needs something the world allows and
  production cannot do, or a witness is not reached because the world is
  too small. Grow the world (a `World:` item when the page changes,
  `reference.md` section 4), or make the model say why production cannot
  do it, from a source. Taking an action or value out of the world to
  hide the trace is shrinking (hard rule 2). Example: `order`'s `App` has
  no admin, so shipping is checked only in `Order`; a witness in `App`
  that an order ships would not be reached (`order/spec/questions.md`,
  "Not modelled yet").

A panic in a rule, `~within` or `~canon` is a bug of the test file: it is
fixed only through a change file that names the rule under Change.

A `Symmetry` problem says the ids given to `~symmetry` are not
interchangeable: something names one of them. Read what tells the two
states apart (a rule, `step`, `~status`), find the id it names, and take
that id out of its group in `Formal.symmetric`; if a group is left with
one id, remove the group. Never answer it by changing the rule or the
status so that they agree: that would be hard rule 2. A `~canon` that
renames ids is the same mistake in another place: its traces are not
runs of `step`, so move the renaming to `~symmetry`
(`reference.md` section 2, Bounds).

## 3. Fixing `step` (a)

1. Make the fix that follows from the source, run `hex fmt`, and run
   `hex test` without `-update`.
2. It passes and `git status --short` lists no file under `testdata/`:
   every golden is unchanged, the bug never reached the agreed page, and
   no change file is needed; show the summary lines and the clean run in
   the report. A check with no golden has no agreed page to compare with:
   name it in the report (in `order`, `App` has none).
3. A golden still fails: a fact of the page changes, so it goes through
   `change` (Why is the trace as printed) and `apply` (`reference.md`
   section 4, "When a change file is needed"). `apply` starts on this
   red check; its section 1 allows that.
4. The rule broke in the middle of `apply`: the fix belongs to the
   change being applied; no new file, go back to `apply` section 4.

Add no regression test: the rule that caught the bug checks it in every
state of the world, which a pinned trace cannot. An Example is added only
when a change file asks for one.

## 4. Questions (b, c)

Write each to `spec/questions.md` in the format of `reference.md`
section 5: the rule and the trace as printed, and the options, each with
what it would change (which cell, which rule). The provisional answer
follows hard rule 1. One that needs a rule to change goes through a
change file that names the rule under Change, marked provisional there,
so the weakening is in front of product. When no answer is clearly the
smallest change, the check stays red: stop and report; do not make it
green.

When the broken rule comes from a change file being applied, add a
pointer to the question under that file's "Questions for product" (the
one edit of a change file this step makes; it never fits the file to the
code), and leave the file in `spec/changes/` until the answer. The tree
goes green again only by the answer, or by setting the change aside (its
edits reverted, the file kept with its pointer); setting aside is the
user's call: offer it in the report, do not do it.

## 5. Rerun

A rule is reported once per run, with one trace, so one fix can uncover
another problem of the same rule or another. Rerun after each fix, and
treat each new trace from section 1.

## 6. Do not

- Weaken, rename, move or remove a rule or witness; change an Example;
  shrink the world (hard rule 2); edit a golden or run `hex test -update`.
- Make `step` reject the trace's last step only because a rejection
  makes the rule hold. Notice it by asking whether the fix follows from
  the source you cite: if the rule would also allow another fix and no
  source picks this one, it is (c), not (a).

## 7. Report

- The summary line of each failing check, before and after.
- Per problem: its trace as printed, its class (a to d), the source
  cited or "no source", and what was done (the fix, the change file, the
  question number).
- What is still red, and why.
