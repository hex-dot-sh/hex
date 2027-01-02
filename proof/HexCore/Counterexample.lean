import HexCore.Soundness

/-!
# With a wrong rule, a program gets stuck

The rule for `let` has two halves, and the rule for closures one. Without any
of the three, the rules give a type to a program that gets stuck.
-/

namespace HexCore

/-- Only the value counts: the first hole of the type checker that this
proof was made for. -/
def ignoresAround : Rules := { hexRules with generic := fun _ vs e => vs = [] ∨ e.isConst }

/-- Only the names around count: no value restriction. -/
def ignoresValue : Rules :=
  { hexRules with generic := fun Γ vs _ => ∀ a ∈ vs, ∀ s ∈ Γ, ¬ s.Free a }

/-- Any closure may change the variables around it. -/
def ignoresKept : Rules := { hexRules with keeps := fun _ => True }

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
    (.fn 1 [] <|
      .letIn .var (prim .sharedMake [.op .array [.var 0]]) <|
      .letIn .var (.fn 0 [] (prim .sharedGet [.var 0])) <|
      .ite (prim .unsafeGet [call (.var 0) [], int 0]) (.lit .unit) (.lit .unit)) <|
  call (.var 0) [int 1]

/-- ```rescript
let s = Shared.make([])
let _ = s->Shared.update(_ => [1])
if s->Shared.get->Array.unsafeGet(0) { () } else { () }
``` -/
def noRestriction : Expr :=
  .letIn .var (prim .sharedMake [.op .array []]) <|
  .letIn .wild (prim .sharedUpdate [.var 0, .fn 1 [] (.op .array [int 1])]) <|
  .ite (prim .unsafeGet [prim .sharedGet [.var 0], int 0]) (.lit .unit) (.lit .unit)

/-- ```rescript
let count = () => {
  let mut n = 0
  () => {
    n = n + 1
    n
  }
}
count()()
```
The variable `n` is gone when the closure changes it. -/
def outlives : Expr :=
  .letIn .var
    (.fn 0 [] <| .letMut (int 0) <|
      .fn 0 [0] <| .letIn .wild (.change 0 .assign (prim .add [.var 0, int 1])) (.var 0)) <|
  call (call (.var 0) []) []

/-! ## The rules, for lists written out -/

section
variable {D : Decls} {R : Rules} {Γ : Ctx} {ρ : Option Ty}

/-- An operation on values of the types `ts`, none of them only run. -/
theorem HasType.op' {o es t} (ts : List Ty) (h : All2 (HasType D R Γ ρ .plain) es ts)
    (k : OpOk D o (ts.map (.plain, ·)) t) : HasType D R Γ ρ .plain (.op o es) t := by
  have h := (All2.map_right (f := fun t => (Class.plain, t))
    (P := fun e t => HasType D R Γ ρ t.1 e t.2)).mpr h
  exact .op h.1 (fun i e c u a b => h.2 i e (c, u) a b) k

/-- An operation on values of the classes and types `ts`. -/
theorem HasType.opWith {o es t} (ts : List (Class × Ty))
    (h : All2 (fun e t => HasType D R Γ ρ t.1 e t.2) es ts)
    (k : OpOk D o ts t) : HasType D R Γ ρ .plain (.op o es) t :=
  .op h.1 (fun i e c u a b => h.2 i e (c, u) a b) k

/-- A name used at the type `t`, with `ts` for the variables 0, 1, ... -/
theorem HasType.at {i s t runs} (ts : List Ty) (h : Γ[i]? = some s) (m : s.mode = .val runs)
    (l : s.vars = List.range ts.length)
    (e : s.ty.subst (fun a => (ts[a]?).getD (.var a)) = t) :
    HasType D R Γ ρ (.kept runs) (.var i) t := by
  subst e
  refine .var h m fun a m => ?_
  rw [l, List.mem_range, Nat.not_lt] at m
  simp [List.getElem?_eq_none m]

/-- A name with one type. -/
theorem HasType.one {i t} (h : Γ[i]? = some (Ty.mono t)) : HasType D R Γ ρ .plain (.var i) t :=
  .at [] h rfl rfl (Ty.subst_var t)

/-- A call of a function that is given nothing to run. -/
theorem HasType.call' {f es t} (ts : List Ty) (h : HasType D R Γ ρ .plain f (.fn ts t))
    (k : All2 (HasType D R Γ ρ .plain) es ts) : HasType D R Γ ρ .plain (call f es) t :=
  .op' (.fn ts t :: ts) (.cons h k) (OpOk.call (runs := []))

theorem HasType.prim' {p es t} (ts : List Ty) (h : All2 (HasType D R Γ ρ .plain) es ts)
    (k : PrimOk p ts t) : HasType D R Γ ρ .plain (prim p es) t := .op' ts h (.prim k)

/-- An array literal. -/
theorem HasType.arr {es t} (h : ∀ e ∈ es, HasType D R Γ ρ .plain e t) :
    HasType D R Γ ρ .plain (.op .array es) (.array t) :=
  .op' (es.map fun _ => t)
    (All2.map_right.mpr ⟨rfl, fun i x y hx hy => by
      rw [hx] at hy; cases hy; exact h x (List.mem_of_getElem? hx)⟩)
    (.array (by simp))

/-- A closure that is kept, with nothing known of its parameters. -/
theorem HasType.fn' {n body r} (ps : List Ty) (l : ps.length = n) (k : R.keeps [])
    (h : HasType D R (ps.map Ty.mono ++ Γ.inside .plain [] 0) (some r) .plain body r) :
    HasType D R Γ ρ .plain (.fn n [] body) (.fn ps r) := .fn l k h
end

theorem PatsOk.var1 {D t} : PatsOk D [.var] [t] [t] := .var .nil
theorem PatsOk.wild1 {D t} : PatsOk D [.wild] [t] [] := .wild .nil
theorem Covers.var1 {D t} : Covers D [[.var]] [t] := .skip (.done (List.mem_singleton.mpr rfl))
theorem Covers.wild1 {D t} : Covers D [[.wild]] [t] := .skip (.done (List.mem_singleton.mpr rfl))

section
variable {R : Rules} {Γ : Ctx} {ρ : Option Ty}

/-- The end of the first two programs: something of the type `array<bool>` is
read. -/
theorem HasType.readsBool {D e} (h : HasType D R Γ ρ .plain e (.array .bool)) :
    HasType D R Γ ρ .plain (.ite (prim .unsafeGet [e, int 0]) (.lit .unit) (.lit .unit)) .unit :=
  .ite (.prim' [.array .bool, .int] (.cons h (.cons .lit .nil)) .unsafeGet) .lit .lit
end

theorem hole_typed : HasType noDecls ignoresAround [] none .plain hole .unit := by
  -- `read` takes an `'a`, which is the variable 0.
  refine .letIn (u := .fn [.var 0] .unit) (vs := [0]) (.fn' [.var 0] rfl rfl ?_) .var1 .var1
    (.inr rfl) (.call' [.int] (.at [.int] rfl rfl rfl (by simp [Ty.subst])) (.cons .lit .nil))
  refine .letIn (u := .shared (.array (.var 0))) (vs := []) ?_ .var1 .var1 (.inl rfl) ?_
  · exact .prim' [_] (.cons (.arr (by simpa using HasType.one rfl)) .nil) .sharedMake
  -- `get` is generic in the `'a` of `x` and `s`: this is what is wrong.
  refine .letIn (u := .fn [] (.array (.var 0))) (vs := [0]) ?_ .var1 .var1 (.inr rfl) ?_
  · exact .fn' [] rfl rfl (.prim' [.shared (.array (.var 0))] (.cons (.one rfl) .nil) .sharedGet)
  exact .readsBool (.call' [] (.at [.bool] rfl rfl rfl (by simp [Ty.subst])) .nil)

theorem noRestriction_typed : HasType noDecls ignoresValue [] none .plain noRestriction .unit := by
  -- `s` is made once, but each use may say what is in it.
  refine .letIn (u := .shared (.array (.var 0))) (vs := [0]) ?_ .var1 .var1
    (fun _ _ _ m => nomatch m) ?_
  · exact .prim' [_] (.cons (.arr (by simp)) .nil) .sharedMake
  refine .letIn (vs := []) (.opWith [(.plain, .shared (.array .int)),
      (.here, .fn [.array .int] (.array .int))]
    (.cons (.at [.int] rfl rfl rfl (by simp [Ty.subst])) (.cons (.run (.fn' [_] rfl rfl
      (.arr (by simp only [List.mem_singleton, forall_eq]; exact .lit)))) .nil))
    .sharedUpdate) .wild1 .wild1 (fun _ m => nomatch m) ?_
  exact .readsBool (.prim' [.shared (.array .bool)]
    (.cons (.at [.bool] rfl rfl rfl (by simp [Ty.subst])) .nil) .sharedGet)

theorem outlives_typed : HasType noDecls ignoresKept [] none .plain outlives .int := by
  refine .letIn (u := .fn [] (.fn [] .int)) (vs := []) (.fn' [] rfl trivial ?_) .var1 .var1
    (.inl rfl) (.call' [] (.call' [] (.one rfl) .nil) .nil)
  refine .letMut (u := .int) .lit ?_
  -- The closure is what `count` returns, and it changes `n`: this is wrong.
  refine .fn (runs := []) (ps := []) rfl trivial ?_
  refine .letIn (vs := []) (.change (s := ⟨[], .int, .mutable⟩) rfl rfl .assign ?_) .wild1 .wild1
    (.inl rfl) (.varMut (s := ⟨[], .int, .mutable⟩) rfl rfl)
  exact .prim' [.int, .int] (.cons (.varMut (s := ⟨[], .int, .mutable⟩) rfl rfl) (.cons .lit .nil))
    .add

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
    ∃ e t s, HasType noDecls ignoresAround [] none .plain e t ∧ Steps (init e) s ∧ step s = .stuck :=
  let ⟨s, a, b⟩ := run_stuck 100 (init hole) (by decide)
  ⟨hole, .unit, s, hole_typed, a, b⟩

/-- **Without the value restriction, a program with a type gets stuck.** -/
theorem ignoring_the_value_is_unsound :
    ∃ e t s, HasType noDecls ignoresValue [] none .plain e t ∧ Steps (init e) s ∧ step s = .stuck :=
  let ⟨s, a, b⟩ := run_stuck 100 (init noRestriction) (by decide)
  ⟨noRestriction, .unit, s, noRestriction_typed, a, b⟩

/-- **If a closure that is kept could change a variable, a program with a type
would get stuck.** -/
theorem changing_when_kept_is_unsound :
    ∃ e t s, HasType noDecls ignoresKept [] none .plain e t ∧ Steps (init e) s ∧ step s = .stuck :=
  let ⟨s, a, b⟩ := run_stuck 100 (init outlives) (by decide)
  ⟨outlives, .int, s, outlives_typed, a, b⟩

/-- The rules of Hex give none of the three programs a type. -/
theorem hole_not_typed {t} : ¬ HasType noDecls hexRules [] none .plain hole t := by
  intro h
  obtain ⟨s, a, b⟩ := run_stuck 100 (init hole) (by decide)
  exact progress (steps_ok (init_ok h) a) b

theorem noRestriction_not_typed {t} : ¬ HasType noDecls hexRules [] none .plain noRestriction t := by
  intro h
  obtain ⟨s, a, b⟩ := run_stuck 100 (init noRestriction) (by decide)
  exact progress (steps_ok (init_ok h) a) b

theorem outlives_not_typed {t} : ¬ HasType noDecls hexRules [] none .plain outlives t := by
  intro h
  obtain ⟨s, a, b⟩ := run_stuck 100 (init outlives) (by decide)
  exact progress (steps_ok (init_ok h) a) b

end HexCore
