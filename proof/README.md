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
| `HexCore/Types.lean` | Types, generic types of names (`Scheme`), declared types |
| `HexCore/Syntax.lean` | Programs, values, patterns, and which values are only built |
| `HexCore/Machine.lean` | How a program runs, step by step |
| `HexCore/Typing.lean` | The typing rules |
| `HexCore/Values.lean` | Which values are of a type; patterns; no case left out |
| `HexCore/Soundness.lean` | The proof, and the main theorems at its end |
| `HexCore/Counterexample.lean` | Two wrong rules for `let`, and the programs that get stuck |
| `HexCore/Examples.lean` | A program that uses most rules, with its type and its result |

Names in programs are numbers: 0 is the innermost name in scope. Each example
shows the program as Hex beside it.

## The main theorems

**A well-typed program does not get stuck.** Take a program `e` that the rules
give the type `t`, with no name in scope, and let it run for any number of
steps, to the state `s`. Then it is done, with a value of type `t`; or it has
panicked; or it can take another step.

```lean
theorem soundness {e t s} (h : HasType D letRule [] none e t) (st : Steps (init e) s) :
    (∃ v S, step s = .done v ∧ ValOk D S v t) ∨ step s = .panicked ∨ ∃ s', step s = .next s'
```

`D` is the variant types the program declares, any at all; `S` the types of
what is in the store.

**Progress and preservation**, of which that is made. `StateOk D T s` says that
the state fits together: the value being computed has the type that what waits
for it needs, and what is in the store has the type its place was made with.

```lean
theorem progress {s} (h : StateOk D T s) : step s ≠ .stuck
theorem preservation {s s'} (h : StateOk D T s) (st : step s = .next s') : StateOk D T s'
```

**Both halves of the rule for `let` are needed.** A `let` is generic only when
its value computes nothing, and only in variables that nothing around it has.
Leave out either half and there is a program with a type that gets stuck:

```lean
theorem ignoring_what_is_around_is_unsound :
    ∃ e t s, HasType noDecls ignoresAround [] none e t ∧ Steps (init e) s ∧ step s = .stuck
theorem ignoring_the_value_is_unsound :
    ∃ e t s, HasType noDecls ignoresValue [] none e t ∧ Steps (init e) s ∧ step s = .stuck
```

The first is the hole that Hex had (`let s = Shared.make([])`, then
`let get = () => s->Shared.get` used at two types).

**A generic value computes nothing.** The machine makes the value of such a
`let` at once. That is the value it would have come to step by step, with the
store as it was:

```lean
theorem evalConst_runs (env : Env) : ∀ (e : Expr) (v : Val), evalConst env e = some v →
    ∀ K M, Steps ⟨.eval env e, K, M⟩ ⟨.value v, K, M⟩
```

## Each rule, and where it comes from

Sections are those of `docs/spec/reference.md`. The rules follow what
`crates/hex-types/src/recheck.rs` checks.

| Rule in `Typing.lean` | Says | Reference |
| --- | --- | --- |
| `HasType.lit` | A literal has its type | 2 |
| `HasType.var` | A name has its type, with one type for each variable it is generic in | 5, type variables |
| `HasType.fn` | A function's parameters have one type each in its body, which gives what it returns | 5 |
| `OpOk.call` | As many arguments as parameters, each of its parameter's type | 5 |
| `OpOk.tuple`, `.array`, `.ctor` | Tuples, arrays of one type, constructors of a declared type | 7 |
| `PrimOk` | Arithmetic, comparison, `Array.length`, `Array.unsafeGet`, `panic` | 3, 7, 11 |
| `PrimOk.sharedMake`, `.sharedGet`, `.sharedUpdate` | `Shared` holds values of one type | 12 |
| `HasType.ite` | Both branches have one type | 6 |
| `HasType.switch`, `PatsOk` | Each case fits the value, a guard is a `bool`, the cases have one type | 6 |
| `Covers` | The cases without a guard leave nothing out | 6 |
| `HasType.letIn`, `letRule` | The pattern always matches; when the name is generic | 4; D21.8 |
| `HasType.letRec` | Functions have one type in their own bodies and are generic after | 4 |
| `HasType.ret` | What is returned has the function's type; `return` fits anywhere | 4, early return |

Some forms of Hex are short for others here: `let p = e else { ... }`, `??`,
`try` and `try ... catch` are a `switch`, `&&` and `||` an `if`, a statement a
`let _ =`, a pipe a call.

## What the core leaves out

- `let mut`, `mut` fields and parameters, loops, `break` and `continue`.
- Tasks, channels and `SharedMap`: here one task runs alone.
- Records, optional fields, labeled and optional parameters, partial
  application; type aliases and `opaque`.
- Traits and `where`, `@deriving`, `From` in `try`, `Json`.
- Numbers other than `int`, and its overflow, which panics in Hex and never
  happens here; `float`, `char`; patterns with ranges and arrays.
- `Shared.update` inside its own function on the same value, which panics in
  Hex; here the outer one wins.
- Finding the types: the rules say whether types fit, not how to infer them.
- Memory, native code, the compiler, the runtime and the standard library.
