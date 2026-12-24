# Step `change`: write a change file

Turn a product request, or a trace the checker found, into one file
`spec/changes/NNN-slug.md` that product can read and agree to and that
`apply` can follow item by item. **This step writes no code**: not in
`src/`, not in a test, not a golden.

Open `reference.md` section 4 (the template and a filled example) and
section 5 (the questions file) before writing.

## 1. Read before writing

1. Run `hex test`. If it fails, stop and report it (`SKILL.md` hard
   rule 6): a change written on a red model cannot be checked.
2. Find the module or modules the request touches (`src/domain/`, or
   `src/` in a flat project). Read each `<Module>.hex` and
   `<Module>.test.hex`: `status`, `action`, `error`, `effect`, `step`, and
   the lists of `Formal.verify` in the `verify...` function.
3. Read the current spec page of each: `hex verify <Module>` (status 2
   with a list of modules means the name has no model check). Note the
   summary line, the rules with their exact sentences, the witnesses, and
   the table cell of every status and action the request names: each
   Change item quotes what that cell does today ("was: rejected
   `AlreadyShipped`"), so that product and `apply` read the same before.
4. Read `spec/questions.md` and every file in `spec/changes/`. If an
   open question already covers the request, point to it instead of
   asking again. If a change in flight touches the same rules or cells,
   say so in Why and in your report; do not merge the two files.
5. From a trace: replay it on the page or with `hex verify --play`, and
   decide whether it shows a bug in `step` (the rules say what should
   happen and `step` does otherwise) or a policy nobody decided (the
   rules do not say), as `counterexample.md` section 2 does it, by
   sources. A bug goes back to that step; a question goes under
   Questions, below.

## 2. Number and name

The next number is one more than the highest in `spec/changes/` and
`spec/archive/` together, three digits (`001`). Numbers are never reused:
an applied file keeps its number in `spec/archive/`.

```sh
ls spec/changes spec/archive 2>/dev/null | grep -E '^[0-9]{3}-' | sort | tail -1
```

The slug is a few lowercase words joined by `-` that say what changes:
`001-late-confirmation.md`, `002-guest-login.md`.

## 3. Write the file

Follow the template of `reference.md` section 4: `# Change: <one line>`,
`## Why`, one `## <Module>` per module touched (`(new)` after the name of
a new one) with `### Add`, `### Change` and `### Remove`, then
`## Examples` and `## Questions for product`.

**Why.** What product asked for, in its words, or the trace one numbered
action a line as `verify` printed it, and what is wrong where it ends.

**Names.** `apply` turns each name into code and a product person reads
it on the page, so:

- a status is one word in CamelCase (`RefundDue`): it names a state of
  the diagram;
- an action is what happens, said by who does it: a request
  (`Checkout`, `Cancel`) or news from outside in the past tense
  (`PaymentConfirmed`, `RefundDone`); give the actor (`by the Provider`)
  and the statuses it goes from and to;
- an error says why a step is refused (`LoginRequired`, `NoRefundRunning`);
- an effect says what the shell must do, and to what (`Charge(order,
  amount)`, `PayBack(order, amount)`);
- a rule or witness is named by its sentence, in quotes, exactly as it
  is (or will be) written in the `Formal.verify` list: "money taken has a
  purpose", witness "an order can be shipped".

**Add.** Every new status, action, error, effect, rule and witness, one
a line. A new rule says what it holds. A rule that says something never
happens in a status or a move, or `if A then B`, needs a witness that the
situation is reachable, or it may hold only because nothing gets there
(`reference.md` section 3): find one that already covers it, and add one
here when none does.

**Change.** Every behaviour that changes, as `` `<action>` on `<status>`:
was <old>, now <new> ``, and **every existing rule or witness whose
meaning, sentence, list or body changes**, by its current sentence, with
how (`reference.md` section 4, Items of the format, for a body that
changes and a meaning that does not, and for an Example of an earlier
change).
`apply` may touch no rule that is not named here or under Remove, so a
rule left out here cannot change. A change of world is a `World:` item
(`reference.md` section 4, Items of the format); shrinking one needs the
user's yes, quoted there.

**Remove.** Every status, action, error, effect, rule or witness that
goes, by its exact name or sentence, and every constructor nothing will
produce any more (`reference.md` section 4, dead constructors).

Write `- nothing` under an empty Add, Change or Remove. A module that
embeds a changed one (the root `App`) gets a section of `follows
<Module>: ...` items when its facts will change, and none otherwise
(`reference.md` section 4); check it in its table on `hex verify`.

**Examples.** Each is a sequence of actions in order, then the status
and the effects after them, then the test that will hold it, as in
`reference.md` section 4. Give one for every new behaviour of Change and
every new action of Add, and one for each provisional answer, which it
pins. Each becomes one test in `apply`; name it here.

**Questions for product.** A choice is a question when two reasonable
readings of the request give a user different behaviour (who may do it,
how much money moves, what somebody sees), and the model does not
already answer it (a rule, a table cell, an answered question). Look
hardest at an existing permission or actor that now reaches a status or
effect the request did not name: an admin could cancel before, so may an
admin now cancel a paid order and set off the pay-back? A request that
names who does a new thing ("a customer opens a ticket") decides it for
the actors it names; for the others the action is rejected, and the
report lists that under "read as decided", so the user can say
otherwise. For each question:

1. Add it to `spec/questions.md` with the next free number, in the format
   of `reference.md` section 5: the title; where it came from (the rule
   and the trace as `verify` prints it, the compiler, or a choice the
   model has to make); what the model will do, marked as a provisional
   answer, with where and the Example that will pin it; the other
   answers. Pick the provisional answer as `SKILL.md` hard rule 1 says
   (the smallest change from today, or ask).
2. In the change file, point to it by number:
   `question 4 in [questions.md](../questions.md)`, and mark the items
   that rest on it (`reference.md` section 4, "An item nobody decided").
   A question with no provisional answer makes the file one that waits:
   its `Status:` line says so, and the report says `apply` cannot start.

A question product has answered stays in `spec/questions.md` under its
number: add the answer and its date to it, and keep the rest. The answer
reaches the model through a change file like any other request.

## 4. Do not

- Write or edit code, tests, goldens or the `Formal.verify` lists.
- Answer a product question, or write a policy under Add or Change as if
  it were decided. A provisional answer is written as provisional, with
  the others beside it.
- Weaken a rule to make room for the request. If the request breaks a
  rule, name that rule under Change and say so in Why: product decides.

## 5. Report

- The path of the file, and its one-line title.
- The questions it added or points to, by number, and what was read as
  decided (section 3, Questions).
- What `apply` will need: the rules named under Change and Remove, the
  tests of Examples, any change of a world, and any provisional answer.
- Anything the request asked that the file does not cover, and why.
