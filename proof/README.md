# The rules of Hex's core, proved

This folder states a core of Hex in [Lean 4](https://lean-lang.org) - its
types, its typing rules and how a program runs - and proves that the rules are
right: **a program that they give a type never gets stuck.** Stuck means an
operation given a value it is not for: a number called as a function, `if` on
a string, a `switch` with no case for its value.

It is a proof about the *rules*. It says nothing about the *compiler*: the type
checker in Rust may have a mistake that these rules do not have, and so may the
generated code and the runtime. What the core leaves out is listed below.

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
- Memory: an array is copied when it changes. That Hex does it in place, and
  how it counts references, is not in these theorems.
- Native code, the compiler, the runtime and the standard library.
