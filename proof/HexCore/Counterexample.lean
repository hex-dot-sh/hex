import HexCore.Soundness

/-!
# With a wrong rule for `let`, a program gets stuck

The rule has two halves, and each is needed. Without the one or the other
the rules give a type to a program that gets stuck: `if 1 { ... }`.
-/

namespace HexCore

/-- Only the value counts: the first hole of the type checker that this
proof was made for. -/
def ignoresAround : LetRule := fun _ vs e => vs = [] ∨ e.isConst

/-- Only the names around count: no value restriction. -/
def ignoresValue : LetRule := fun Γ vs _ => ∀ a ∈ vs, ∀ s ∈ Γ, ¬ s.Free a

/-- No type is declared. -/
def noDecls : Decls := fun _ => none

namespace Expr
abbrev int (n : Int) : Expr := .lit (.int n)
abbrev str (s : String) : Expr := .lit (.string s)
abbrev call (f : Expr) (args : List Expr) : Expr := .op .call (f :: args)
abbrev prim (p : Prim) (args : List Expr) : Expr := .op (.prim p) args
end Expr
open Expr

/-- ```rescript
let read = x => {
  let s = Shared.make([x])
  let get = () => s->Shared.get
  if get()->Array.unsafeGet(0) { () } else { () }
}
read(1)
```
`s` holds an array of the one type that `x` has, whatever that is. With the
wrong rule `get` gives an array of any type at each use. -/
def hole : Expr :=
  .letIn .var
    (.fn 1 <|
      .letIn .var (prim .sharedMake [.op .array [.var 0]]) <|
      .letIn .var (.fn 0 (prim .sharedGet [.var 0])) <|
      .ite (prim .unsafeGet [call (.var 0) [], int 0]) (.lit .unit) (.lit .unit)) <|
  call (.var 0) [int 1]

/-- ```rescript
let s = Shared.make([])
let _ = s->Shared.update(_ => [1])
if s->Shared.get->Array.unsafeGet(0) { () } else { () }
``` -/
def noRestriction : Expr :=
  .letIn .var (prim .sharedMake [.op .array []]) <|
  .letIn .wild (prim .sharedUpdate [.var 0, .fn 1 (.op .array [int 1])]) <|
  .ite (prim .unsafeGet [prim .sharedGet [.var 0], int 0]) (.lit .unit) (.lit .unit)

/-! ## The rules, for lists written out -/

section
variable {D : Decls} {R : LetRule} {Γ : Ctx} {ρ : Option Ty}

theorem HasType.op' {o es t} {ts : List Ty} (h : All2 (HasType D R Γ ρ) es ts)
    (k : OpOk D o ts t) : HasType D R Γ ρ (.op o es) t := .op h.1 h.2 k

/-- A name used at the type `t`, with `ts` for the variables 0, 1, ... -/
theorem HasType.at {i s t} (ts : List Ty) (h : Γ[i]? = some s) (l : s.vars = List.range ts.length)
    (e : s.ty.subst (fun a => (ts[a]?).getD (.var a)) = t) : HasType D R Γ ρ (.var i) t := by
  subst e
  refine .var h fun a m => ?_
  rw [l, List.mem_range, Nat.not_lt] at m
  simp [List.getElem?_eq_none m]
end

theorem PatsOk.var1 {D t} : PatsOk D [.var] [t] [t] := .var .nil
theorem PatsOk.wild1 {D t} : PatsOk D [.wild] [t] [] := .wild .nil
theorem Covers.var1 {D t} : Covers D [[.var]] [t] := .skip (.done (List.mem_singleton.mpr rfl))
theorem Covers.wild1 {D t} : Covers D [[.wild]] [t] := .skip (.done (List.mem_singleton.mpr rfl))

/-- The end of both programs: something of the type `array<bool>` is read. -/
theorem HasType.readsBool {D R Γ ρ e} (h : HasType D R Γ ρ e (.array .bool)) :
    HasType D R Γ ρ (.ite (prim .unsafeGet [e, int 0]) (.lit .unit) (.lit .unit)) .unit :=
  .ite (.op' (.cons h (.cons .lit .nil)) (.prim .unsafeGet)) .lit .lit

/-- `_ => [1]`. -/
theorem HasType.givesOne {D R Γ ρ t} :
    HasType D R Γ ρ (.fn 1 (.op .array [int 1])) (.fn [t] (.array .int)) :=
  .fn rfl (.op' (.cons .lit .nil) (.array (by simp [Lit.ty])))

theorem hole_typed : HasType noDecls ignoresAround [] none hole .unit := by
  -- `read` takes an `'a`, which is the variable 0.
  refine .letIn (u := .fn [.var 0] .unit) (vs := [0]) (.fn rfl ?_) .var1 .var1 (.inr rfl)
    (.op' (ts := [.fn [.int] .unit, .int])
      (.cons (.at [.int] rfl rfl (by simp [Ty.subst])) (.cons .lit .nil)) .call)
  refine .letIn (u := .shared (.array (.var 0))) (vs := []) ?_ .var1 .var1 (.inl rfl) ?_
  · exact .op' (.cons (.op' (ts := [.var 0]) (.cons (.at [] rfl rfl (Ty.subst_var _)) .nil)
      (.array (by simp))) .nil)
      (.prim .sharedMake)
  -- `get` is generic in the `'a` of `x` and `s`: this is what is wrong.
  refine .letIn (u := .fn [] (.array (.var 0))) (vs := [0]) ?_ .var1 .var1 (.inr rfl) ?_
  · exact .fn rfl (.op' (.cons (.at [] rfl rfl (Ty.subst_var _)) .nil) (.prim .sharedGet))
  exact .readsBool (.op' (ts := [.fn [] (.array .bool)])
    (.cons (.at [.bool] rfl rfl (by simp [Ty.subst])) .nil) .call)

theorem noRestriction_typed : HasType noDecls ignoresValue [] none noRestriction .unit := by
  refine .letIn (u := .shared (.array (.var 0))) (vs := [0]) ?_ .var1 .var1 (fun _ _ _ m => nomatch m) ?_
  · exact .op' (.cons (.op' (ts := []) .nil (.array (by simp))) .nil) (.prim .sharedMake)
  refine .letIn (vs := []) (.op' (ts := [.shared (.array .int), .fn [.array .int] (.array .int)])
    (.cons (.at [.int] rfl rfl (by simp [Ty.subst])) (.cons .givesOne .nil))
    (.prim .sharedUpdate)) .wild1 .wild1 (fun _ m => by simp at m) ?_
  exact .readsBool (.op' (ts := [.shared (.array .bool)]) (.cons (.at [.bool] rfl rfl (by simp [Ty.subst])) .nil) (.prim .sharedGet))

/-- What `run` says is what the steps do. -/
theorem run_stuck : ∀ n s, (run n s matches .stuck) → ∃ t, Steps s t ∧ step t = .stuck
  | 0, s, h => by simp [run] at h
  | n + 1, s, h => by
    cases e : step s with
    | next t =>
      simp only [run, e] at h
      obtain ⟨u, a, b⟩ := run_stuck n t h
      exact ⟨u, .cons e a, b⟩
    | stuck => exact ⟨s, .refl, e⟩
    | done => simp [run, e] at h
    | panicked => simp [run, e] at h

/-- **Without the look at the names around, a program with a type gets
stuck.** -/
theorem ignoring_what_is_around_is_unsound :
    ∃ e t s, HasType noDecls ignoresAround [] none e t ∧ Steps (init e) s ∧ step s = .stuck :=
  let ⟨s, a, b⟩ := run_stuck 100 (init hole) (by decide)
  ⟨hole, .unit, s, hole_typed, a, b⟩

/-- **Without the value restriction, a program with a type gets stuck.** -/
theorem ignoring_the_value_is_unsound :
    ∃ e t s, HasType noDecls ignoresValue [] none e t ∧ Steps (init e) s ∧ step s = .stuck :=
  let ⟨s, a, b⟩ := run_stuck 100 (init noRestriction) (by decide)
  ⟨noRestriction, .unit, s, noRestriction_typed, a, b⟩

/-- The right rule gives neither program a type. -/
theorem hole_not_typed {t} : ¬ HasType noDecls letRule [] none hole t := fun h => by
  obtain ⟨s, a, b⟩ := run_stuck 100 (init hole) (by decide)
  exact progress (steps_ok (init_ok h) a) b

theorem noRestriction_not_typed {t} : ¬ HasType noDecls letRule [] none noRestriction t := fun h => by
  obtain ⟨s, a, b⟩ := run_stuck 100 (init noRestriction) (by decide)
  exact progress (steps_ok (init_ok h) a) b

end HexCore
