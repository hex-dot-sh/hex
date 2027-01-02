# The rules of Hex's core, proved

This folder states a core of Hex in [Lean 4](https://lean-lang.org) - its
types, its typing rules and how a program runs - and proves that the rules are
right: **a program that they give a type never gets stuck.** Stuck means an
operation given a value it is not for: a number called as a function, `if` on
a string, a `switch` with no case for its value.

A second part (`HexCore/Counts/`) states the rules by which reference counts
are put into a program, and proves that **a program counted by them never uses
an object that was freed, leaves none behind, and computes what it would if
every change made a copy.**

Both are proofs about the *rules*. They say nothing about the *compiler*: the
type checker in Rust may have a mistake that these rules do not have, and so
may the code that counts, the generated code and the runtime. What is left out
is listed below.

## Checking it

With the Lean of `lean-toolchain` on the `PATH` (nothing else is needed, and
not Mathlib):

```
proof/check.sh
```

It builds the proof, prints the axioms of the main theorems, fails when
anything in the folder stands on more than Lean's own three (`propext`,
`Classical.choice`, `Quot.sound`; a `sorry` counts as one), and has the kernel
read the compiled proof a second time. CI does the same
(`.github/workflows/proof.yml`).

## What to read

To believe the result you need to read the statements, not the proofs:

| File | Has |
| --- | --- |
| `HexCore/Types.lean` | Types; names, how they may be used and what they are generic in; declared types |
| `HexCore/Syntax.lean` | Programs, values, patterns, and which values are only built |
| `HexCore/Machine.lean` | How a program runs, step by step |
| `HexCore/Typing.lean` | The typing rules |
| `HexCore/Values.lean` | Which values are of a type; patterns; no case left out |
| `HexCore/Soundness.lean` | The proof, and the main theorems at its end |
| `HexCore/Counterexample.lean` | Three wrong rules, and the programs that get stuck |
| `HexCore/Examples.lean` | Two programs that use most rules, with their types and results |
| `HexCore/Counts/Heap.lean` | A small language with `inc` and `dec`, and its two meanings: with copies, and on a heap with counts |
| `HexCore/Counts/Rules.lean` | When the counts of a program are balanced |
| `HexCore/Counts/Insert.lean` | Where `inc` and `dec` are put, and the theorem about it at its end |
| `HexCore/Counts/Examples.lean` | Counted programs and what is on the heap after; two counted wrongly |

(`HexCore/Counts/Invariant.lean` and `Sound.lean` are proof, but for
`counting_is_right`, told of below.)

Names in programs are numbers: 0 is the innermost name in scope. Each example
shows the program as Hex beside it, and `crates/hex-types/tests/core_proof.rs`
has them for the type checker.

## The main theorems

**A well-typed program does not get stuck.** Take a program `e` that the rules
give the type `t`, with no name in scope, and let it run for any number of
steps, to the state `s`. Then it is done, with a value of type `t`; or it has
panicked; or it can take another step.

```lean
theorem soundness {e t s} (h : HasType D hexRules [] none .plain e t) (st : Steps (init e) s) :
    (∃ v S, step s = .done v ∧ ValOk D S [] v t) ∨ step s = .panicked ∨
      ∃ s', step s = .next s'
```

`D` is the variant types the program declares, any at all; `S` the types of
what is in `Shared`; `.plain` says that the value may be used for anything.

The machine gives a `let mut` variable a place when its block starts and takes
it away when the block ends, however it ends. Using a variable that is gone is
stuck. So the theorem also says that **no closure ever uses a variable after
its block**, which is what the rule about closures is for.

**Progress and preservation**, of which that is made. `StateOk D T s` says that
the state fits together: the value being computed has the type that what waits
for it needs, and what is in the memory has the type its place was made with.

```lean
theorem progress {s} (h : StateOk D T s) : step s ≠ .stuck
theorem preservation {s s'} (h : StateOk D T s) (st : step s = .next s') : StateOk D T s'
```

**Three rules that cannot be left out.** A `let` is generic only when its value
computes nothing, and only in variables that nothing around it has; and a
closure that is kept changes no variable from outside. Leave out any of the
three and there is a program with a type that gets stuck:

```lean
theorem ignoring_what_is_around_is_unsound :
    ∃ e t s, HasType noDecls ignoresAround [] none .plain e t ∧ Steps (init e) s ∧ step s = .stuck
theorem ignoring_the_value_is_unsound :
    ∃ e t s, HasType noDecls ignoresValue [] none .plain e t ∧ Steps (init e) s ∧ step s = .stuck
theorem changing_when_kept_is_unsound :
    ∃ e t s, HasType noDecls ignoresKept [] none .plain e t ∧ Steps (init e) s ∧ step s = .stuck
```

The first is the kind of hole that Hex had (`let s = Shared.make([])`, then
`let get = () => s->Shared.get` used at two types).

**A generic value computes nothing.** The machine makes the value of such a
`let` at once. That is the value it would have come to step by step, with the
memory as it was:

```lean
theorem evalConst_runs (M : Mem) (env : Env) : ∀ (e : Expr) (v : Val),
    evalConst M.cells env e = some v → ∀ K, Steps ⟨.eval env e, K, M⟩ ⟨.value v, K, M⟩
```

## The reference counts

This part has a language of its own, close to what the compiler counts
(`crates/hex-codegen/src/ir.rs`): no types, each variable set once, one thing
per step. A `Prog` has two meanings. In `Copies.call` a value is a tree, a
change makes a new tree, and `inc` and `dec` do nothing. In `Counted.call`
there is a heap of objects with counts: an object is freed when its count comes
to 0, and an array is changed in place when its count is 1 and copied when it
is not. An address is never used again, so any use of an object that was freed
gives `wrong`.

**A program with the counts put in is right.** Take a program `P` without
counts, that uses only names in scope and gives calls the right number of
arguments (`P.Scoped`). Put the counts in (`P.insert`) and call its function
`f`, with at most `n` calls inside each other. Then the heap gives the same
result as copies do, `t`; and when that result is given back, no object is
left. Where one panics the other does.

```lean
theorem inserted_counts_are_right {P : Prog} (s : P.Scoped) {n f : Nat} :
    match Copies.call P n f [] with
    | .ok t => ∃ w H, Counted.call P.insert n f [] [] = .ok (w, H) ∧ Rep H t w ∧
        ∃ H', Counted.dec H w = some H' ∧ ∀ l, H'.at l = none
    | .panic => Counted.call P.insert n f [] [] = .panic
    | .timeout => Counted.call P.insert n f [] [] = .timeout
    | .wrong => True
```

The last line is for programs that make no sense even with copies, such as
adding to an array; refusing those is what types are for. `Rep H t w` says that
the word `w` on the heap `H` stands for the tree `t`.

Each parameter is owned (the function takes over the argument's reference) or
borrowed (the caller keeps it). The theorem holds **whichever is said of each**.
Here a step that changes an array takes it over, so a borrowed one gets an
`inc` first and is copied. In the compiler the check whether an array is unique
is a step of its own that only reads, so there `Modes::infer` must make such a
parameter owned; that it does is not proved.

**Where the counts are does not matter, only that they add up.** `insert` is
one way; `counting_is_right` says the same of any program where every
reference is used up exactly once (`Prog.Balanced`), so also of one where a
`dec` was moved:

```lean
theorem counting_is_right {P : Prog} (b : P.Balanced) {n f : Nat} :
    match Copies.call P n f [] with
    | .ok t => ∃ w H, Counted.call P n f [] [] = .ok (w, H) ∧ Rep H t w ∧
        ∃ H', Counted.dec H w = some H' ∧ ∀ l, H'.at l = none
    | ...
```

`missing_inc_not_balanced` and `missing_dec_not_balanced` are two programs the
rules refuse; the first uses an object that was freed, the second leaves one.

| Here | Says | In `rc.rs` |
| --- | --- | --- |
| `Rhs.takes`, `Rhs.lends` | What a step takes over, and what it only reads | `uses` |
| `incs`, `extra` | An `inc` before a variable is taken over that stays live, is borrowed, is also read by the step, or is taken over again | `insert_block` |
| `decs` where a block goes on | A `dec` after the last use, or where a variable is set and never used | `insert_block` |
| `decs` where a branch or function starts | What it does not use is given up first | `insert_block`, `insert` |
| `Rhs.peek` | What is read from a borrowed variable is borrowed, and not counted | `borrowed` |
| `Fun.owned` | Which parameters are taken over | `Modes` |
| `unshare` | Changed in place when nothing else holds it, else copied | overview, Memory model |

That `insert` and `insert_block` agree was seen by reading them; nothing checks
it by machine.

## Each rule, and where it comes from

Sections are those of `docs/spec/reference.md`. The rules for types follow what
`crates/hex-types/src/recheck.rs` checks, those for closures
`crates/hex-types/src/escape.rs`.

| Rule in `Typing.lean` | Says | Reference |
| --- | --- | --- |
| `HasType.lit` | A literal has its type | 2 |
| `HasType.var` | A name has its type, with one type for each variable it is generic in | 5, type variables |
| `HasType.fn` | A function's parameters have one type each in its body, which gives what it returns; a closure that is kept changes nothing outside | 5, closures |
| `HasType.fnHere` | A closure written where it is only run may change variables | 5, closures |
| `HasType.varHere`, `OpOk.callHere` | A parameter that a function only runs can be called, or given on to be run | 5, closures |
| `HasType.run`, `.forget` | What may be kept may be run | 5, closures |
| `Mode.inside` | A closure sees a variable it does not change as the value of the moment | 5, closures |
| `OpOk.call` | As many arguments as parameters, each of its parameter's type | 5 |
| `OpOk.tuple`, `.array`, `.ctor` | Tuples, arrays of one type, constructors of a declared type | 7 |
| `PrimOk` | Arithmetic, comparison, `Array.length`, `Array.unsafeGet`, `panic`, `Shared.make`, `Shared.get` | 3, 7, 11, 12 |
| `OpOk.sharedUpdate` | `Shared` holds values of one type; `update` runs its function on the spot | 12 |
| `HasType.ite` | Both branches have one type | 6 |
| `HasType.switch`, `PatsOk` | Each case fits the value, a guard is a `bool`, the cases have one type | 6 |
| `Covers` | The cases without a guard leave nothing out | 6 |
| `HasType.letIn`, `.letFn`, `hexRules` | The pattern always matches; when the name is generic; what is known of a function's parameters | 4; D21.8 |
| `HasType.letRec` | Functions have one type in their own bodies and are generic after | 4 |
| `HasType.letMut`, `.varMut`, `.change`, `ChangeOk` | A variable has one type; `x = e`, `x->Array.push(e)`, `x[i] = e` | 4, mutable variables; 7 |
| `HasType.while` | Loops have type `unit` | 6 |
| `HasType.ret` | What is returned has the function's type; `return` fits anywhere | 4, early return |

Some forms of Hex are short for others here: `let p = e else { ... }`, `??`,
`try` and `try ... catch` are a `switch`; `&&` and `||` an `if`; a statement a
`let _ =`; a pipe a call; `(mut v) => ...` a function that starts with
`let mut v = v`; `for` over a range a `while`.

## Where Hex and the rules differ

Each was tried with `hex`; the test named above keeps the ones that can be seen
in a program. In all of them Hex refuses more than it must, so none is a hole.

- A function that only runs its closure is known as such by the name it was
  declared with. Hex does not carry that over to another name
  (`let r = run`); the rules here do, and it is sound.
- `xs->Array.push({ xs->Array.push(1); 2 })` is refused, though the argument is
  a block and no closure, while `xs[0] = { xs->Array.push(1); 2 }` is fine. The
  rules here allow both, and the last write works on the new array.
- A generic `let` whose function reads a `let mut` variable is not generic in
  Hex (`reads_changing` in `check.rs`), because the compiler makes a generic
  value again at each use. Here the value is made once, so there is no such
  rule. Neither the reference nor `recheck.rs` has it: a mistake in it would
  change what a program prints, and the second look would not see it.
- `recheck.rs` takes any `-x` and any template string for a value that computes
  nothing; `check.rs` takes `-` of a literal only, and templates without
  `${ }`. The narrower rule is the right one, for the same reason.

## What the core leaves out

- `mut` fields, places inside places (`xs[i][j] = v`), `Shared.modify`, and
  functions of the standard library that change a variable while they run a
  closure (`Array.sort`); `break` and `continue`; `for` over an array.
- Which variables a closure changes: Hex finds the list, here it is written in
  the program (`Expr.fn`). The theorems hold whatever list is written.
- Tasks, channels and `SharedMap`: here one task runs alone.
- Records, optional fields, labeled and optional parameters, partial
  application; type aliases and `opaque`.
- Traits and `where`, `@deriving`, `From` in `try`, `Json`.
- Numbers other than `int`, and its overflow, which panics in Hex and never
  happens here; `float`, `char`; patterns with ranges and arrays.
- `Shared.update` inside its own function on the same value, which panics in
  Hex; here the outer one wins.
- Finding the types: the rules say whether types fit, not how to infer them.
- The two parts are not joined: no theorem says that a program of the first
  part, brought into the language of the second, means the same. In the first
  an array is simply copied when it changes.
- Of the counts: what a **panic** gives back (`on panic`), so after a panic the
  theorem says nothing of what is left; loops, `break`, and variables that are
  set again (recursion stands for loops); `Shared`, boxes and closures, and
  with them cycles; counts changed by several tasks at once; reading without
  counting from a variable that is owned (`lend_reads`); top-level values,
  which are never freed; and what is done to make counting cheaper: building
  in the memory of a dead object (`reuse`), `dec` of a known shape
  (`specialize`), taking a part out before it is changed (`take_over_parts`).
- Native code, the compiler, the runtime and the standard library.
