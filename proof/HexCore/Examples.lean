import HexCore.Counterexample

/-!
# A program the rules give a type

It uses most of them: a recursive type, a recursive function that is generic
after its definition, a generic `let` used at two types, `Shared`, a guard
and an early `return`.
-/

namespace HexCore
open Expr

/-- `type rec list<'a> = Nil | Cons('a, list<'a>)` is type 0. -/
def lists : Decls
  | 0 => some ⟨1, [[], [.var 0, .named 0 [.var 0]]]⟩
  | _ + 1 => none

abbrev Ty.list (t : Ty) : Ty := .named 0 [t]
abbrev Expr.nil : Expr := .op (.ctor 0 0) []
abbrev Expr.cons (x xs : Expr) : Expr := .op (.ctor 0 1) [x, xs]

/-- ```rescript
(f, xs) => switch xs {
  | Nil => Nil
  | Cons(x, rest) => Cons(f(x), map(f, rest))
}
``` -/
def mapBody : Expr :=
  .switch (.var 1) [
    (.ctor 0 0 [], none, nil),
    (.ctor 0 1 [.var, .var], none,
      cons (call (.var 2) [.var 0]) (call (.var 4) [.var 2, .var 1]))]

/-- ```rescript
l => switch l {
  | Cons(x, _) if x < 1 => return Nil
  | _ => l
}
``` -/
def dropSmall : Expr :=
  .fn 1 <| .switch (.var 0) [
    (.ctor 0 1 [.var, .wild], some (prim .lt [.var 0, int 1]), .ret nil),
    (.wild, none, .var 0)]

/-- ```rescript
let rec map = (f, xs) => ...
let id = x => x
let s = Shared.make(map(id, Cons(1, Nil)))
let _ = s->Shared.update(l => ...)
(s->Shared.get, map(x => x < 2, Cons(1, Nil)), id("a"))
``` -/
def example1 : Expr :=
  .letRec [(2, mapBody)] <|
  .letIn .var (.fn 1 (.var 0)) <|
  .letIn .var (prim .sharedMake [call (.var 1) [.var 0, cons (int 1) nil]]) <|
  .letIn .wild (prim .sharedUpdate [.var 0, dropSmall]) <|
  .op .tuple [prim .sharedGet [.var 0],
    call (.var 2) [.fn 1 (prim .lt [.var 0, int 2]), cons (int 1) nil],
    call (.var 1) [str "a"]]

section
variable {R : LetRule} {Γ : Ctx} {ρ : Option Ty}

theorem typeNil {t} : HasType lists R Γ ρ nil (.list t) :=
  .op' (ts := []) .nil (.ctor (pl := []) rfl rfl rfl)

theorem typeCons {x xs t} (h : HasType lists R Γ ρ x t) (k : HasType lists R Γ ρ xs (.list t)) :
    HasType lists R Γ ρ (cons x xs) (.list t) := by
  refine .op' (ts := [t, .list t]) (.cons h (.cons k .nil)) ?_
  simpa [Ty.subst, Ty.inst] using
    OpOk.ctor (D := lists) (t := 0) (k := 1) (pl := [.var 0, .named 0 [.var 0]]) (as := [t])
      rfl rfl rfl

theorem patCons {p q bs t} (h : PatsOk lists [p, q] [t, .list t] bs) :
    PatsOk lists [.ctor 0 1 [p, q]] [.list t] bs := by
  refine .ctor (pl := [.var 0, .named 0 [.var 0]]) rfl rfl rfl rfl ?_
  simpa [Ty.subst, Ty.inst] using h

/-- A name with one type. -/
theorem HasType.one {D i t} (h : Γ[i]? = some (Ty.mono t)) : HasType D R Γ ρ (.var i) t :=
  .at [] h rfl (Ty.subst_var t)
end

theorem mapBody_typed {Γ : Ctx}
    (h : Γ[2]? = some (Ty.mono (.fn [.fn [.var 0] (.var 1), .list (.var 0)] (.list (.var 1)))))
    (hf : Γ[0]? = some (Ty.mono (.fn [.var 0] (.var 1))))
    (hx : Γ[1]? = some (Ty.mono (.list (.var 0)))) :
    HasType lists letRule Γ (some (.list (.var 1))) mapBody (.list (.var 1)) := by
  refine .switch (u := .list (.var 0)) (bss := fun | 0 => [] | _ => [.var 0, .list (.var 0)])
    (.one hx) ?_ ?_ ?_ ?_
  · intro i p g b e
    match i, e with
    | 0, e => cases e; exact .ctor (pl := []) rfl rfl rfl rfl .nil
    | 1, e => cases e; exact patCons (.var (.var .nil))
  · intro i p g b e
    match i, e with
    | 0, e => cases e
    | 1, e => cases e
  · intro i p g b e
    match i, e with
    | 0, e => cases e; exact typeNil
    | 1, e =>
      cases e
      exact typeCons
        (.op' (ts := [.fn [.var 0] (.var 1), .var 0]) (.cons (.one hf) (.cons (.one rfl) .nil)) .call)
        (.op' (ts := [.fn [.fn [.var 0] (.var 1), .list (.var 0)] (.list (.var 1)),
            .fn [.var 0] (.var 1), .list (.var 0)])
          (.cons (.one h) (.cons (.one hf) (.cons (.one rfl) .nil))) .call)
  · refine .ctors rfl fun k pl e => ?_
    match k, e with
    | 0, e => cases e; exact .done (List.mem_of_getElem? (i := 0) rfl)
    | 1, e => cases e; exact .skip (.skip (.done (List.mem_of_getElem? (i := 0) rfl)))

theorem dropSmall_typed {Γ ρ} :
    HasType lists letRule Γ ρ dropSmall (.fn [.list .int] (.list .int)) := by
  refine .fn rfl (.switch (u := .list .int) (bss := fun | 0 => [.int] | _ => [])
    (.one rfl) ?_ ?_ ?_ ?_)
  · intro i p g b e
    match i, e with
    | 0, e => cases e; exact patCons (.var (.wild .nil))
    | 1, e => cases e; exact .wild1
  · intro i p g b e
    match i, e with
    | 0, e =>
      cases e
      exact .op' (ts := [.int, .int]) (.cons (.one rfl) (.cons .lit .nil)) (.prim .lt)
    | 1, e => cases e
  · intro i p g b e
    match i, e with
    | 0, e => cases e; exact .ret typeNil
    | 1, e => cases e; exact .one rfl
  · exact .skip (.done (List.mem_of_getElem? (i := 0) rfl))

theorem example1_typed :
    HasType lists letRule [] none example1 (.tuple [.list .int, .list .bool, .string]) := by
  refine .letRec (ts := [.fn [.fn [.var 0] (.var 1), .list (.var 0)] (.list (.var 1))])
    (vs := [0, 1]) rfl ?_ (by simp) ?_
  · intro i n b u e k
    match i, e, k with
    | 0, e, k => cases e; cases k; exact .fn rfl (mapBody_typed rfl rfl rfl)
  have map : ∀ {Γ : Ctx} {i : Nat} (a b : Ty),
      Γ[i]? = some ⟨[0, 1], .fn [.fn [.var 0] (.var 1), .list (.var 0)] (.list (.var 1))⟩ →
      HasType lists letRule Γ none (.var i) (.fn [.fn [a] b, .list a] (.list b)) :=
    fun a b h => .at [a, b] h rfl (by simp [Ty.subst])
  have one : ∀ {Γ : Ctx}, HasType lists letRule Γ none (cons (int 1) nil) (.list .int) :=
    typeCons .lit typeNil
  -- `id` is generic in a variable that nothing around it has.
  refine .letIn (u := .fn [.var 2] (.var 2)) (vs := [2]) (.fn rfl (.one rfl)) .var1 .var1
    (.inr ⟨rfl, ?_⟩) ?_
  · intro a ha s hs
    simp only [List.mem_singleton, List.map_cons, List.map_nil, List.append_nil] at ha hs
    subst ha hs; exact Scheme.not_free (by decide)
  have id : ∀ {Γ : Ctx} {i : Nat} (a : Ty), Γ[i]? = some ⟨[2], .fn [.var 2] (.var 2)⟩ →
      HasType lists letRule Γ none (.var i) (.fn [a] a) := fun a h => by
    have := HasType.var (D := lists) (R := letRule) (ρ := none) h
      (σ := fun v => if v = 2 then a else .var v) (fun v m => by simp at m; simp [m])
    simpa [Ty.subst] using this
  -- `Shared.make(...)` is computed, so `s` has one type.
  refine .letIn (u := .shared (.list .int)) (vs := []) ?_ .var1 .var1 (.inl rfl) ?_
  · exact .op' (ts := [.list .int])
      (.cons (.op' (ts := [.fn [.fn [.int] .int, .list .int] (.list .int), .fn [.int] .int, .list .int])
        (.cons (map _ _ rfl) (.cons (id _ rfl) (.cons one .nil))) .call) .nil) (.prim .sharedMake)
  refine .letIn (u := .list .int) (vs := []) ?_ .wild1 .wild1 (.inl rfl) ?_
  · exact .op' (ts := [.shared (.list .int), .fn [.list .int] (.list .int)])
      (.cons (.one rfl) (.cons dropSmall_typed .nil)) (.prim .sharedUpdate)
  refine .op' (.cons ?_ (.cons ?_ (.cons ?_ .nil))) .tuple
  · exact .op' (ts := [.shared (.list .int)]) (.cons (.one rfl) .nil) (.prim .sharedGet)
  · exact .op' (ts := [.fn [.fn [.int] .bool, .list .int] (.list .bool), .fn [.int] .bool, .list .int])
      (.cons (map _ _ rfl) (.cons (.fn rfl (.op' (ts := [.int, .int])
        (.cons (.one rfl) (.cons .lit .nil)) (.prim .lt))) (.cons one .nil))) .call
  · exact .op' (ts := [.fn [.string] .string, .string]) (.cons (id _ rfl) (.cons .lit .nil)) .call

/-- What the theorem says of it. -/
theorem example1_never_stuck {s} (h : Steps (init example1) s) : step s ≠ .stuck :=
  progress (steps_ok (init_ok example1_typed) h)

/-- And what it comes to: `(Cons(1, Nil), Cons(true, Nil), "a")`. -/
example : (run 200 (init example1) matches .done (.tuple [
    .ctor 0 1 [.lit (.int 1), .ctor 0 0 []],
    .ctor 0 1 [.lit (.bool true), .ctor 0 0 []],
    .lit (.string "a")])) = true := by decide

end HexCore
