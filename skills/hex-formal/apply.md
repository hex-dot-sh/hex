# Step `apply`: apply one change file

Turn one `spec/changes/NNN-slug.md` into code and tests, and show that
the spec page changed exactly as it says. Work in the package folder
(where `hex.toml` is), in order; "stop" means: report (section 8).

## 1. Before any edit

1. Run `hex test`. If it fails, stop (`SKILL.md` hard rule 6): a red
   model is the `counterexample` step's work, not part of this change.
   One exception: a change file whose Why is the trace of the failing
   check (`counterexample.md` section 3) starts on that red check, and
   only that one. A change that is half applied (its code or rule already
   in the tree, `hex test` red) counts as a rule broken in the middle of
   `apply`: go to `counterexample.md` with this change file as the first
   source, and take "before" from the last commit without the change
   (below).
   A change file with a `Status: waits for question N` line is not
   applied: stop, and name the question.
2. `hex test` writes `target/`. If `git status --porcelain target` prints
   `?? target/`, add a line `target/` to `.gitignore`, and say so in the
   report: build output does not belong in the change.
3. Save "before" in `target/formal-before/`, a fixed folder, because a
   shell variable does not survive between your commands: the JSON
   document (stdlib section 7, `hex verify --json`; one JSON value a line
   per package), a copy of `src/` for the guard and the golden diff, and
   the program of section 5.

```sh
rm -rf target/formal-before && mkdir -p target/formal-before
hex verify --json > target/formal-before/verify.json
cp -R src target/formal-before/src
cat > target/formal-before/facts.jq <<'EOF'
. as $doc | $doc.checks[] as $c
| "\($doc.package) \($c.module).\($c.function)" as $k
| ( "\($k) holds \($c.holds)",
    ($c.bounds | "\($k) bounds maxDepth=\(.maxDepth) maxStates=\(.maxStates) runs=\(.runs) seed=\(.seed)"),
    ($c.rules[] | "\($k) rule \(.kind) \"\(.name)\": \(.result)"),
    ($c.witnesses[] | "\($k) witness \(.kind) \"\(.name)\": \(.result)"),
    ($c.warnings[] | "\($k) warning \(.)"),
    (($c.statuses // [])[] | "\($k) status \(.)"),
    (($c.moves // [])[] | "\($k) move \(.from) -[\(.action)]-> \(.to)"),
    (($c.table // "") | split("\n") | map(select(startswith("| "))) | select(length > 0)
      | (.[0] | split("|")[2:-1] | map(gsub("^ +| +$"; ""))) as $acts
      | .[1:][] | (split("|")[1:-1] | map(gsub("^ +| +$"; ""))) as $row
      | range(0; $acts | length) as $i
      | ($row[$i + 1] | (capture("rejected: (?<e>.*)$").e // empty)
         | scan("[A-Z][A-Za-z0-9_]*(?:\\([^()]*\\))?"))
      | "\($k) reject \($row[0]) -[\($acts[$i])]-> \(.)"),
    ($c.views[] as $v
      | (($v.statuses // [])[] | "\($k) view \"\($v.name)\" status \(.)"),
        (($v.moves // [])[] | "\($k) view \"\($v.name)\" move \(.from) -[\(.action)]-> \(.to)")))
EOF
```

For a half-applied change, run the block above with these two lines in
place of its second and third, from the package folder, where
`<commit>` is the last commit without the change (`HEAD` when its edits
are not committed); when no such commit exists, say in the report that
the comparison has no "before", and run `hex test -update` (section 6)
only with the user's yes:

```sh
mkdir -p target/formal-before/tree && git archive <commit> | tar -x -C target/formal-before/tree
(cd target/formal-before/tree && hex verify --json > ../verify.json) && cp -R target/formal-before/tree/src target/formal-before/src
```

## 2. Read the change file

List per module every item under Add, Change and Remove, every Example
with its test name, and every question it points to (open them in
`spec/questions.md`). Sections 3, 5 and 6 check against this list.

## 3. Edit the model and its tests

A `## <Module> (new)` section is written with `model.md`, inside this
step: its facts are all Add items of this comparison.

1. Types: the new constructors of `status`, `action`, `error`, `effect`.
   `@noWildcard` makes the compiler name each `switch` that must decide
   a new constructor; decide each, never with `_`. A case the change file
   does not decide is a question (hard rule 1), not a guess.
2. `step`: the behaviours of Add and Change, nothing else. Leave a
   pointer on the code a change made: `// (spec/changes/001).`, above
   the `|` line of an arm that spans lines, and above the `/** */` of
   an item that has one (`reference.md` section 4).
3. Remove items: delete each constructor named there; the compiler
   names every place that still mentions it. Never keep one alive to
   keep a table column (`reference.md` section 4, dead constructors).
4. Rules and witnesses: a new one goes into its list of `Formal.verify`
   in the `verify...` function, as a sentence and a function with a doc
   comment that says the same (`reference.md` section 2, Rules). A rule
   under Change changes as the file says; one under Remove leaves its list.
5. One test per Example, under the name the change file gives, with
   `// The example of spec/changes/001-late-confirmation.md, as written there.`
   An Example that pins a provisional answer has the `PROVISIONAL` line
   after it (`reference.md` section 4).
6. A world changes only by a `World:` item of the change file.
7. Run `hex fmt` after editing code, so the diffs show only the change.

**The guard.** Check, and keep the result for the report:

- every rule and witness of "before" is still in the code, under the same
  sentence and in the same list, unless the change file names it under
  Change or Remove;
- no existing rule function's body changed unless its rule is named under
  Change: run `diff -ru -x testdata target/formal-before/src src` and
  read every hunk of a `.test.hex` file;
- no bound is smaller (`~within`, `~maxDepth`, `~maxStates`, what `~init`
  and `~actions` hold) unless a `World:` item quotes the user's yes.

If the checks cannot pass without breaking the guard, stop: the cause is
a bug in `step` or a question for product (section 4), not a thing to
patch.

## 4. Run `hex test`

Only `Test.golden` failures are expected now (the spec page changed).
For any other failure:

- **A problem of a check** (a broken rule, a witness not reached, a
  panic): follow `counterexample.md`, with this change file as the first
  source. A fix of `step` belongs to this change: no new change file.
- **A failing Example test.** `step` is wrong, or the Example is, and
  an Example changes only through the change file: say which.
- **A difference of the gate** (`Formal.follow`, in a wired project):
  the shell does not yet do what the changed model says. Do the items of
  `wire.md` section 2 the change touches (and its section 4 for what
  they add), and read the difference as `wire.md` section 5 says; the
  model is not edited to fit the shell.

## 5. Compare the facts

One line per fact (rules, witnesses, warnings, statuses, moves, rejected
cells as status, action and error, views; counts left out), then diff:

```sh
hex verify --json > target/formal-before/verify-after.json
for f in verify verify-after; do
  jq -r -f target/formal-before/facts.jq target/formal-before/$f.json | sort > target/formal-before/$f.txt
done
diff target/formal-before/verify.txt target/formal-before/verify-after.txt
```

Taking "only an admin ships" out of `Order`'s list shows as:

```text
196d195
< order Order.verifyRulesHoldInEveryReachableOrder rule moves "only an admin ships": holds
```

Rejections are read from the check's table (views draw none): a cell
that refuses `Cancel` on `Shipped` is `... reject Shipped -[Cancel]-> AlreadyShipped`. Match both
ways and list every line that does not match:

- each `<` or `>` line is named by the change file: an Add, Change or
  Remove item, a move or rejection its behaviours imply, or a `follows`
  item of an embedding module;
- each item of the change file shows as a diff line, or as an Example
  test that passes (an effect, or a step that keeps its status, shows
  only in a test).

A check missing from "after" is a difference too. While the list is not
empty the change is not applied: fix the code, or stop and report the
list. Never edit the change file to fit the code. A gap in the file
(something the code needs that no item names: an accessor a rule of
another module reads) is not that: stop the edit, add the item in the
`change` step before the code that needs it, and say so in the report.

## 6. Goldens and prose

1. Only when section 5 matches and `hex test` fails on nothing but
   `Test.golden`: run `hex test -update` (it rewrites goldens even while
   other tests fail, hence not earlier).
2. Read the `testdata/` hunks of `diff -ru target/formal-before/src src`.
   Each hunk must be named by an Add, Change or Remove item, as in
   section 5; a hunk no item names means the code did something the
   change file did not say: stop.
3. Run `hex test`: it must pass.
4. Prose that quotes counts goes stale: search the project's README and
   `spec/*.md` (not `spec/archive/`) for each count the summary line
   changed ("10 rules", "4 witnesses", states, steps), fix them in this
   change, and list them in the report.

## 7. Archive

1. `mkdir -p spec/archive`, then move the file under the same name:
   `mv spec/changes/NNN-slug.md spec/archive/`.
2. Rewrite its pointers in `src/` (pointer comments, Example test
   comments) from `spec/changes/NNN` to `spec/archive/NNN`; after,
   `grep -rn "spec/changes/NNN" src` finds nothing.
3. Run `hex test` once more, then `rm -rf target/formal-before`.

## 8. Report

- The summary line of each check as printed, before and after.
- The rules and witnesses added, changed and removed, by sentence.
- The guard: held, or what broke it and why you stopped.
- The comparison and the golden hunks: matched, or what did not match.
- Each rule that broke: a bug in `step` (fixed how) or a question (its
  number, and any provisional answer with its Example).
- In a wired project, the gate's summary line as printed, and what the
  shell needed (`wire.md` section 7).
- The prose counts fixed, and `.gitignore` if you changed it.
- What was not done: a section skipped or stopped, the file not archived.

When `counterexample` ran from inside this step, this is the only
report, and it carries `counterexample.md` section 7's lines per problem.

A rewrite of `step` that changes no fact needs no change file
(`reference.md` section 4): run sections 1, 5 and 6.2 alone, and show the
empty diffs in the report as the evidence.
