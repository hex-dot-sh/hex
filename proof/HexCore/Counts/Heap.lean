import HexCore.Lists

/-!
# Reference counts: programs on a heap

A small language like the one `crates/hex-codegen/src/ir.rs` has, after the
types are gone: variables are assigned once and never changed, each step does
one thing. It is given two meanings.

- **With copies** (`Copies.eval`): a value is a tree. Changing an array makes
  a new tree, and `inc` and `dec` do nothing. This is what a program means.
- **On a heap** (`Counted.eval`): a value is a number or the address of an
  object with a count. `inc` and `dec` change the count; an object whose count
  comes to 0 is freed; an array that nothing else holds is changed in place.
  Addresses are never used again, so using an object that was freed is seen:
  the result is then `wrong`.

`Sound.lean` proves that for a program counted by the rules of `Rules.lean`
the two agree, and `Insert.lean` puts such counts into a program.
-/

namespace HexCore.Counts

abbrev Name := Nat

/-- What a variable is set to. -/
inductive Rhs where
  | int (n : Int)
  | add (y z : Name)
  /-- Element or field `i` of `y`, with a reference of its own. Panics when
  there is none. Borrows `y` and `i`. -/
  | get (y i : Name)
  /-- The same without counting: `y` must be borrowed, and so is what is read. -/
  | peek (y i : Name)
  /-- A new object, which takes over what it holds. -/
  | new (tag : Nat) (ys : List Name)
  /-- `y` with `z` in place `i`. Takes over `y` and `z`, borrows `i`. -/
  | set (y i z : Name)
  /-- `y` with `z` at its end. Takes over both. -/
  | push (y z : Name)
  /-- A function takes over the arguments its parameters own and borrows the
  others. -/
  | call (f : Nat) (ys : List Name)
  deriving Repr, DecidableEq

inductive Code where
  /-- The value of the block. Takes over `x`. -/
  | ret (x : Name)
  | inc (x : Name) (k : Code)
  | dec (x : Name) (k : Code)
  | set (x : Name) (r : Rhs) (k : Code)
  /-- `a` when `x` is the number `t` or an object with the tag `t`, else `b`.
  Borrows `x`. -/
  | test (x : Name) (t : Nat) (a b : Code)
  /-- `x` is the value of the block `c`; then `k`. -/
  | block (x : Name) (c k : Code)
  deriving Repr, DecidableEq

/-- The parameters are the names 0, 1, ...; `owned` says of each whether the
function takes over its argument. -/
structure Fun where
  owned : List Bool
  body : Code
  deriving Repr, DecidableEq

abbrev Prog := List Fun

inductive Res (α : Type) where
  | ok (a : α)
  | panic
  /-- What the proof is about: something that cannot be done with this value,
  or an object that is no longer there. -/
  | wrong
  /-- More calls inside each other than were allowed for. -/
  | timeout
  deriving Repr, DecidableEq

def Res.bind {α β} : Res α → (α → Res β) → Res β
  | .ok a, f => f a
  | .panic, _ => .panic
  | .wrong, _ => .wrong
  | .timeout, _ => .timeout

/-- `none` is `e`. -/
def Res.of {α} (e : Res α) : Option α → Res α
  | some a => .ok a
  | none => e

/-- The value of the names, with `x` set to `a`. -/
def upd {α} (env : Name → α) (x : Name) (a : α) : Name → α := fun y => if y = x then a else env y

/-- Element `n` of a list, which a negative `n` is outside of. -/
def nth {α} (xs : List α) (n : Int) : Option α := if n < 0 then none else xs[n.toNat]?

/-- The values of the parameters. -/
def args {α} (d : α) (xs : List α) : Name → α := fun i => xs[i]?.getD d

/-! ## With copies -/

inductive Tree where
  | int (n : Int)
  | node (tag : Nat) (fields : List Tree)
  deriving Repr

namespace Copies

def isTag (t : Nat) : Tree → Bool
  | .int n => n = t
  | .node tag _ => tag = t

def rhs (call : Nat → List Tree → Res Tree) (env : Name → Tree) : Rhs → Res Tree
  | .int n => .ok (.int n)
  | .add y z =>
    match env y, env z with
    | .int a, .int b => .ok (.int (a + b))
    | _, _ => .wrong
  | .get y i | .peek y i =>
    match env y, env i with
    | .node _ fs, .int n => .of .panic (nth fs n)
    | _, _ => .wrong
  | .new tag ys => .ok (.node tag (ys.map env))
  | .set y i z =>
    match env y, env i with
    | .node tag fs, .int n =>
      match nth fs n with
      | some _ => .ok (.node tag (fs.set n.toNat (env z)))
      | none => .panic
    | _, _ => .wrong
  | .push y z =>
    match env y with
    | .node tag fs => .ok (.node tag (fs ++ [env z]))
    | _ => .wrong
  | .call f ys => call f (ys.map env)

def code (call : Nat → List Tree → Res Tree) : Code → (Name → Tree) → Res Tree
  | .ret x, env => .ok (env x)
  | .inc _ k, env | .dec _ k, env => code call k env
  | .set x r k, env => (rhs call env r).bind fun v => code call k (upd env x v)
  | .test x t a b, env => if isTag t (env x) then code call a env else code call b env
  | .block x c k, env => (code call c env).bind fun v => code call k (upd env x v)

/-- Calls the function `f`, with at most `n` calls inside each other. -/
def call (P : Prog) : Nat → Nat → List Tree → Res Tree
  | 0, _, _ => .timeout
  | n + 1, f, vs =>
    match P[f]? with
    | some g =>
      if vs.length = g.owned.length then code (call P n) g.body (args (.int 0) vs) else .wrong
    | none => .wrong

end Copies

/-! ## On a heap -/

inductive Word where
  | int (n : Int)
  | ref (l : Nat)
  deriving Repr, DecidableEq

structure Obj where
  count : Nat
  tag : Nat
  fields : List Word
  deriving Repr, DecidableEq

/-- The objects by their addresses; `none` where one was freed. -/
abbrev Heap := List (Option Obj)

/-- The object at `l`, if it is there. -/
def Heap.at (H : Heap) (l : Nat) : Option Obj := H[l]?.join

/-- The heap with `o` at `l`. -/
def Heap.put (H : Heap) (l : Nat) (o : Option Obj) : Heap := H.set l o

/-- All that objects hold. -/
def Heap.held (H : Heap) : List Word := H.flatMap fun
  | some o => o.fields
  | none => []

namespace Counted

/-- One reference more. -/
def inc (H : Heap) : Word → Option Heap
  | .int _ => some H
  | .ref l => (H.at l).map fun o => H.put l (some { o with count := o.count + 1 })

def incAll (H : Heap) : List Word → Option Heap
  | [] => some H
  | w :: ws => (inc H w).bind (incAll · ws)

/-- One reference less for each of `ws`. An object that nothing holds any
more is freed, and what it held loses a reference too. `n` bounds the number
of rounds; `dec` gives enough. -/
def release : Nat → List Word → Heap → Option Heap
  | _, [], H => some H
  | 0, _ :: _, _ => none
  | n + 1, .int _ :: ws, H => release n ws H
  | n + 1, .ref l :: ws, H =>
    match H.at l with
    | some o =>
      if o.count = 1 then release n (o.fields ++ ws) (H.put l none)
      else release n ws (H.put l (some { o with count := o.count - 1 }))
    | none => none

def dec (H : Heap) (w : Word) : Option Heap := release (1 + H.held.length) [w] H

/-- The object at `l`, or a copy of it when something else holds it too: one
that nothing else holds, to be changed in place. -/
def unshare (H : Heap) (l : Nat) : Option (Nat × Heap) :=
  (H.at l).bind fun o =>
    if o.count = 1 then some (l, H)
    else
      ((incAll H o.fields).bind (dec · (.ref l))).map fun H =>
        (H.length, H ++ [some { o with count := 1 }])

def isTag (H : Heap) (t : Nat) : Word → Option Bool
  | .int n => some (n = t)
  | .ref l => (H.at l).map fun o => o.tag = t

def rhs (call : Nat → List Word → Heap → Res (Word × Heap)) (env : Name → Word) (H : Heap) :
    Rhs → Res (Word × Heap)
  | .int n => .ok (.int n, H)
  | .add y z =>
    match env y, env z with
    | .int a, .int b => .ok (.int (a + b), H)
    | _, _ => .wrong
  | .get y i =>
    match env y, env i with
    | .ref l, .int n =>
      match H.at l with
      | some o =>
        match nth o.fields n with
        | some w => .of .wrong ((inc H w).map (w, ·))
        | none => .panic
      | none => .wrong
    | _, _ => .wrong
  | .peek y i =>
    match env y, env i with
    | .ref l, .int n =>
      match H.at l with
      | some o => .of .panic ((nth o.fields n).map (·, H))
      | none => .wrong
    | _, _ => .wrong
  | .new tag ys => .ok (.ref H.length, H ++ [some ⟨1, tag, ys.map env⟩])
  | .set y i z =>
    match env y, env i with
    | .ref l, .int n =>
      match unshare H l with
      | some (l, H) =>
        match H.at l with
        | some o =>
          match nth o.fields n with
          | some old =>
            .of .wrong ((dec (H.put l (some { o with fields := o.fields.set n.toNat (env z) }))
              old).map (.ref l, ·))
          | none => .panic
        | none => .wrong
      | none => .wrong
    | _, _ => .wrong
  | .push y z =>
    match env y with
    | .ref l =>
      match unshare H l with
      | some (l, H) =>
        match H.at l with
        | some o => .ok (.ref l, H.put l (some { o with fields := o.fields ++ [env z] }))
        | none => .wrong
      | none => .wrong
    | _ => .wrong
  | .call f ys => call f (ys.map env) H

def code (call : Nat → List Word → Heap → Res (Word × Heap)) :
    Code → (Name → Word) → Heap → Res (Word × Heap)
  | .ret x, env, H => .ok (env x, H)
  | .inc x k, env, H => (Res.of .wrong (inc H (env x))).bind (code call k env)
  | .dec x k, env, H => (Res.of .wrong (dec H (env x))).bind (code call k env)
  | .set x r k, env, H =>
    (rhs call env H r).bind fun (w, H) => code call k (upd env x w) H
  | .test x t a b, env, H =>
    match isTag H t (env x) with
    | some true => code call a env H
    | some false => code call b env H
    | none => .wrong
  | .block x c k, env, H => (code call c env H).bind fun (w, H) => code call k (upd env x w) H

/-- Calls the function `f`, with at most `n` calls inside each other. -/
def call (P : Prog) : Nat → Nat → List Word → Heap → Res (Word × Heap)
  | 0, _, _, _ => .timeout
  | n + 1, f, ws, H =>
    match P[f]? with
    | some g =>
      if ws.length = g.owned.length then code (call P n) g.body (args (.int 0) ws) H else .wrong
    | none => .wrong

end Counted
end HexCore.Counts
