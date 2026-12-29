import HexCore.Counterexample

/-!
# Programs the rules give a type

Two that use most of the rules between them. Hex prints the same results for
them.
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
  .fn 1 [] <| .switch (.var 0) [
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
  .letIn .var (.fn 1 [] (.var 0)) <|
  .letIn .var (prim .sharedMake [call (.var 1) [.var 0, cons (int 1) nil]]) <|
  .letIn .wild (prim .sharedUpdate [.var 0, dropSmall]) <|
  .op .tuple [prim .sharedGet [.var 0],
    call (.var 2) [.fn 1 [] (prim .lt [.var 0, int 2]), cons (int 1) nil],
    call (.var 1) [str "a"]]

section
variable {R : Rules} {Γ : Ctx} {ρ : Option Ty}

theorem typeNil {t} : HasType lists R Γ ρ .plain nil (.list t) :=
  .op' [] .nil (.ctor (pl := []) rfl rfl rfl)

theorem typeCons {x xs t} (h : HasType lists R Γ ρ .plain x t)
    (k : HasType lists R Γ ρ .plain xs (.list t)) :
    HasType lists R Γ ρ .plain (cons x xs) (.list t) := by
  refine .op' [t, .list t] (.cons h (.cons k .nil)) ?_
  simpa [Ty.subst, Ty.inst] using
    OpOk.ctor (D := lists) (t := 0) (k := 1) (pl := [.var 0, .named 0 [.var 0]]) (as := [t])
      rfl rfl rfl

theorem patCons {p q bs t} (h : PatsOk lists [p, q] [t, .list t] bs) :
    PatsOk lists [.ctor 0 1 [p, q]] [.list t] bs := by
  refine .ctor (pl := [.var 0, .named 0 [.var 0]]) rfl rfl rfl rfl ?_
  simpa [Ty.subst, Ty.inst] using h

end

/-- `map`: its type, and that it runs the function it is given and no more. -/
abbrev mapType : List Bool × Ty :=
  ([true, false], .fn [.fn [.var 0] (.var 1), .list (.var 0)] (.list (.var 1)))

theorem mapBody_typed {Γ : Ctx} (h : Γ[2]? = some ⟨[], mapType.2, .val mapType.1⟩)
    (hf : Γ[0]? = some ⟨[], .fn [.var 0] (.var 1), .here⟩)
    (hx : Γ[1]? = some (Ty.mono (.list (.var 0)))) :
    HasType lists hexRules Γ (some (.list (.var 1))) .plain mapBody (.list (.var 1)) := by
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
      refine typeCons ?_ ?_
      · -- `f(x)`: `f` is only run.
        exact .opWith [(.here, .fn [.var 0] (.var 1)), (.plain, .var 0)]
          (.cons (.varHere (s := ⟨[], _, .here⟩) (by exact hf) rfl) (.cons (.one rfl) .nil)) .callHere
      · -- `map(f, rest)`: `f` goes where it is only run too.
        exact .opWith [(.kept mapType.1, mapType.2), (.here, .fn [.var 0] (.var 1)),
            (.plain, .list (.var 0))]
          (.cons (.at (s := ⟨[], mapType.2, _⟩) [] (by exact h) rfl rfl (Ty.subst_var _))
            (.cons (.varHere (s := ⟨[], _, .here⟩) (by exact hf) rfl)
            (.cons (.one rfl) .nil))) .call
  · refine .ctors rfl fun k pl e => ?_
    match k, e with
    | 0, e => cases e; exact .done (List.mem_of_getElem? (i := 0) rfl)
    | 1, e => cases e; exact .skip (.skip (.done (List.mem_of_getElem? (i := 0) rfl)))

theorem dropSmall_typed {Γ ρ} :
    HasType lists hexRules Γ ρ .plain dropSmall (.fn [.list .int] (.list .int)) := by
  refine .fn' [.list .int] rfl rfl (.switch (u := .list .int)
    (bss := fun | 0 => [.int] | _ => []) (.one rfl) ?_ ?_ ?_ ?_)
  · intro i p g b e
    match i, e with
    | 0, e => cases e; exact patCons (.var (.wild .nil))
    | 1, e => cases e; exact .wild1
  · intro i p g b e
    match i, e with
    | 0, e => cases e; exact .prim' [.int, .int] (.cons (.one rfl) (.cons .lit .nil)) .lt
    | 1, e => cases e
  · intro i p g b e
    match i, e with
    | 0, e => cases e; exact .ret typeNil
    | 1, e => cases e; exact .one rfl
  · exact .skip (.done (List.mem_of_getElem? (i := 0) rfl))

theorem example1_typed :
    HasType lists hexRules [] none .plain example1 (.tuple [.list .int, .list .bool, .string]) := by
  refine .letRec (ts := [mapType]) (vs := [0, 1]) rfl ?_ (fun _ _ _ m => nomatch m) ?_
  · intro i n b runs u e k
    match i, e, k with
    | 0, e, k => cases e; cases k; exact .fn rfl rfl (mapBody_typed rfl rfl rfl)
  -- Calls of `map` with a function from `a` to `b`.
  have map : ∀ {Γ : Ctx} {i : Nat} {f xs : Expr} (a b : Ty),
      Γ[i]? = some ⟨[0, 1], mapType.2, .val mapType.1⟩ →
      HasType lists hexRules Γ none .plain f (.fn [a] b) →
      HasType lists hexRules Γ none .plain xs (.list a) →
      HasType lists hexRules Γ none .plain (call (.var i) [f, xs]) (.list b) := fun a b h hf hx =>
    .opWith [(.kept mapType.1, .fn [.fn [a] b, .list a] (.list b)), (.here, .fn [a] b),
        (.plain, .list a)]
      (.cons (.at [a, b] h rfl rfl (by simp [Ty.subst])) (.cons (.run hf) (.cons hx .nil))) .call
  have one : ∀ {Γ : Ctx}, HasType lists hexRules Γ none .plain (cons (int 1) nil) (.list .int) :=
    typeCons .lit typeNil
  -- `id` is generic in a variable that nothing around it has.
  refine .letIn (u := .fn [.var 2] (.var 2)) (vs := [2]) (.fn' [_] rfl rfl (.one rfl)) .var1 .var1
    (.inr ⟨rfl, ?_⟩) ?_
  · intro a ha s hs
    simp only [List.mem_singleton, List.map_cons, List.map_nil, List.append_nil] at ha hs
    subst ha hs; exact Scheme.not_free (by decide)
  have id : ∀ {Γ : Ctx} {i : Nat} (a : Ty), Γ[i]? = some ⟨[2], .fn [.var 2] (.var 2), .val []⟩ →
      HasType lists hexRules Γ none .plain (.var i) (.fn [a] a) := fun a h => by
    have := HasType.var (D := lists) (R := hexRules) (ρ := none) h rfl
      (σ := fun v => if v = 2 then a else .var v) (fun v m => by simp at m; simp [m])
    simpa [Ty.subst] using this
  -- `Shared.make(...)` is computed, so `s` has one type.
  refine .letIn (u := .shared (.list .int)) (vs := []) ?_ .var1 .var1 (.inl rfl) ?_
  · exact .prim' [.list .int] (.cons (map _ _ rfl (id _ rfl) one) .nil) .sharedMake
  refine .letIn (u := .list .int) (vs := []) ?_ .wild1 .wild1 (.inl rfl) ?_
  · exact .opWith [(.plain, .shared (.list .int)), (.here, .fn [.list .int] (.list .int))]
      (.cons (.one rfl) (.cons (.run dropSmall_typed) .nil)) .sharedUpdate
  refine .op' _ (.cons ?_ (.cons ?_ (.cons ?_ .nil))) .tuple
  · exact .prim' [.shared (.list .int)] (.cons (.one rfl) .nil) .sharedGet
  · exact map .int .bool rfl
      (.fn' [.int] rfl rfl (.prim' [.int, .int] (.cons (.one rfl) (.cons .lit .nil)) .lt)) one
  · exact .call' [.string] (id _ rfl) (.cons .lit .nil)

/-- What the theorem says of it. -/
theorem example1_never_stuck {s} (h : Steps (init example1) s) : step s ≠ .stuck :=
  progress (steps_ok (init_ok example1_typed) h)

/-- And what it comes to: `(Cons(1, Nil), Cons(true, Nil), "a")`. -/
example : (run 200 (init example1) matches .done (.tuple [
    .ctor 0 1 [.lit (.int 1), .ctor 0 0 []],
    .ctor 0 1 [.lit (.bool true), .ctor 0 0 []],
    .lit (.string "a")])) = true := by decide

/-! ## Variables -/

/-- `e; rest`, where `rest` sees the same names. -/
abbrev Expr.seq (e rest : Expr) : Expr := .letIn .wild e rest

/-- ```rescript
let twice = f => {
  f()
  f()
}
let mut n = [0]
let old = n
let mut i = 0
while i < 2 {
  twice(() => n->Array.push(i))
  i = i + 1
}
n[0] = 9
let seen = () => n
n = []
(old, seen(), n)
``` -/
def example2 : Expr :=
  .letIn .var (.fn 1 [] (.seq (call (.var 0) []) (call (.var 0) []))) <|
  .letMut (.op .array [int 0]) <|
  .letIn .var (.var 0) <|
  .letMut (int 0) <|
  .seq (.while (prim .lt [.var 0, int 2]) <|
    .seq (call (.var 3) [.fn 0 [2] (.change 2 .push (.var 0))]) <|
    .change 0 .assign (prim .add [.var 0, int 1])) <|
  .seq (.change 2 .setAt (.op .tuple [int 0, int 9])) <|
  .letIn .var (.fn 0 [] (.var 2)) <|
  .seq (.change 3 .assign (.op .array [])) <|
  .op .tuple [.var 2, call (.var 0) [], .var 3]

theorem example2_typed : HasType noDecls hexRules [] none .plain example2
    (.tuple [.array .int, .array .int, .array .int]) := by
  -- `twice` only runs what it is given.
  refine .letFn (runs := [true]) (u := .fn [.fn [] .unit] .unit) (vs := []) ?_ (.inl rfl) ?_
  · have f : ∀ {Γ : Ctx} {ρ}, Γ[0]? = some ⟨[], .fn [] .unit, .here⟩ →
        HasType noDecls hexRules Γ ρ .plain (call (.var 0) []) .unit := fun h =>
      .opWith [(.here, .fn [] .unit)] (.cons (.varHere h rfl) .nil) (.callHere (ps := []))
    exact .fn (ps := [.fn [] .unit]) rfl rfl
      (.letIn (vs := []) (f rfl) .wild1 .wild1 (.inl rfl) (f rfl))
  have ints : ∀ {Γ : Ctx} {ρ}, HasType noDecls hexRules Γ ρ .plain (.op .array [int 0]) (.array .int) :=
    .arr (by simp only [List.mem_singleton, forall_eq]; exact .lit)
  refine .letMut (u := .array .int) ints ?_
  refine .letIn (vs := []) (u := .array .int)
    (.varMut (s := ⟨[], .array .int, .mutable⟩) rfl rfl) .var1 .var1 (.inl rfl) ?_
  refine .letMut (u := .int) .lit ?_
  have var : ∀ {Γ : Ctx} {ρ i t}, Γ[i]? = some ⟨[], t, .mutable⟩ →
      HasType noDecls hexRules Γ ρ .plain (.var i) t := fun h => .varMut h rfl
  refine .letIn (vs := []) (.while (t := .unit) ?_ ?_) .wild1 .wild1 (.inl rfl) ?_
  · exact .prim' [.int, .int] (.cons (var rfl) (.cons .lit .nil)) .lt
  · refine .letIn (vs := []) (.opWith [(.kept [true], .fn [.fn [] .unit] .unit),
        (.here, .fn [] .unit)] (.cons (.at [] rfl rfl rfl (Ty.subst_var _)) (.cons ?_ .nil)) .call)
      .wild1 .wild1 (.inl rfl) ?_
    · -- The closure changes `n`, and may, as `twice` only runs it. Inside, `i` is a value.
      exact .fnHere (ps := []) rfl
        (.change (s := ⟨[], .array .int, .mutable⟩) rfl rfl .push (.one rfl))
    · exact .change (s := ⟨[], .int, .mutable⟩) rfl rfl .assign
        (.prim' [.int, .int] (.cons (var rfl) (.cons .lit .nil)) .add)
  refine .letIn (vs := []) (.change (s := ⟨[], .array .int, .mutable⟩) rfl rfl .setAt
    (.op' [.int, .int] (.cons .lit (.cons .lit .nil)) .tuple)) .wild1 .wild1 (.inl rfl) ?_
  refine .letIn (vs := []) (u := .fn [] (.array .int)) (.fn' [] rfl rfl (.one rfl)) .var1 .var1
    (.inl rfl) ?_
  refine .letIn (vs := []) (.change (s := ⟨[], .array .int, .mutable⟩) rfl rfl .assign
    (.arr (by simp))) .wild1 .wild1 (.inl rfl) ?_
  exact .op' [_, _, _] (.cons (.one rfl) (.cons (.call' [] (.one rfl) .nil) (.cons (var rfl) .nil)))
    .tuple

/-- `([0], [9, 0, 0, 1, 1], [])`: `old` and `seen` have what `n` was. -/
example : (run 300 (init example2) matches .done (.tuple [
    .array [.lit (.int 0)],
    .array [.lit (.int 9), .lit (.int 0), .lit (.int 0), .lit (.int 1), .lit (.int 1)],
    .array []])) = true := by decide

end HexCore
