import HexCore.Machine

/-!
# The rules

`HasType` at the end of this file is the type system. `D` are the types the
program declares. `R` are the two rules that matter most, so that the same
definition states the right ones (`hexRules`) and wrong ones
(`Counterexample.lean`).
-/

namespace HexCore

/-! ## Patterns -/

/-- The patterns `ps`, side by side, fit values of the types `ts` and give
names of the types `bs`. -/
inductive PatsOk (D : Decls) : List Pat → List Ty → List Ty → Prop
  | nil : PatsOk D [] [] []
  | wild {ps t ts bs} : PatsOk D ps ts bs → PatsOk D (.wild :: ps) (t :: ts) bs
  | var {ps t ts bs} : PatsOk D ps ts bs → PatsOk D (.var :: ps) (t :: ts) (t :: bs)
  | lit {l ps ts bs} : PatsOk D ps ts bs → PatsOk D (.lit l :: ps) (l.ty :: ts) bs
  | tuple {qs us ps ts bs} : qs.length = us.length → PatsOk D (qs ++ ps) (us ++ ts) bs →
      PatsOk D (.tuple qs :: ps) (.tuple us :: ts) bs
  | ctor {t k d pl as qs ps ts bs} : D t = some d → d.ctors[k]? = some pl →
      as.length = d.params → qs.length = pl.length →
      PatsOk D (qs ++ ps) (pl.map (Ty.subst (Ty.inst as)) ++ ts) bs →
      PatsOk D (.ctor t k qs :: ps) (.named t as :: ts) bs
  | as {p ps t ts bs} : PatsOk D (p :: ps) (t :: ts) bs →
      PatsOk D (.as p :: ps) (t :: ts) (t :: bs)
  /-- Both sides bind the same names. -/
  | or {p q ps t ts bs} : PatsOk D (p :: ps) (t :: ts) bs → PatsOk D (q :: ps) (t :: ts) bs →
      PatsOk D (.or p q :: ps) (t :: ts) bs

/-! ### Patterns that leave no case out

As `crates/hex-types/src/exhaustive.rs`, after Maranget: a table of patterns,
one row for each arm and one column for each value, is taken apart column by
column. -/

/-- What a value is made of, as far as a pattern can tell. -/
inductive Head where
  | tuple
  | ctor (t k : Nat)
  | lit (l : Lit)
  deriving DecidableEq

/-- The rows of patterns, for the `n` parts of a value with the head `h`,
that a pattern asks of them. No row: the pattern does not match. -/
def Pat.parts (h : Head) (n : Nat) : Pat → List (List Pat)
  | .wild | .var => [List.replicate n .wild]
  | .lit l => if h = .lit l ∧ n = 0 then [[]] else []
  | .tuple qs => if h = .tuple ∧ qs.length = n then [qs] else []
  | .ctor t k qs => if h = .ctor t k ∧ qs.length = n then [qs] else []
  | .as p => p.parts h n
  | .or p q => p.parts h n ++ q.parts h n

/-- The pattern matches every value. -/
def Pat.always : Pat → Bool
  | .wild | .var => true
  | .as p => p.always
  | .or p q => p.always || q.always
  | _ => false

/-- The rows left for the parts of a first value with the head `h`. -/
def open_ (h : Head) (n : Nat) (rows : List (List Pat)) : List (List Pat) :=
  rows.flatMap fun
    | [] => []
    | p :: ps => (p.parts h n).map (· ++ ps)

/-- The rows left when nothing is known of the first value. -/
def skip (rows : List (List Pat)) : List (List Pat) :=
  rows.filterMap fun
    | [] => none
    | p :: ps => if p.always then some ps else none

/-- Whatever values of the types `ts` come, one of the rows matches. -/
inductive Covers (D : Decls) : List (List Pat) → List Ty → Prop
  | done {rows} : [] ∈ rows → Covers D rows []
  | skip {rows t ts} : Covers D (skip rows) ts → Covers D rows (t :: ts)
  | unit {rows ts} : Covers D (open_ (.lit .unit) 0 rows) ts → Covers D rows (.unit :: ts)
  | bool {rows ts} : Covers D (open_ (.lit (.bool true)) 0 rows) ts →
      Covers D (open_ (.lit (.bool false)) 0 rows) ts → Covers D rows (.bool :: ts)
  | tuple {rows us ts} : Covers D (open_ .tuple us.length rows) (us ++ ts) →
      Covers D rows (.tuple us :: ts)
  | ctors {rows t d as ts} : D t = some d →
      (∀ k pl, d.ctors[k]? = some pl → Covers D (open_ (.ctor t k) pl.length rows)
        (pl.map (Ty.subst (Ty.inst as)) ++ ts)) →
      Covers D rows (.named t as :: ts)

/-! ## Operations -/

inductive PrimOk : Prim → List Ty → Ty → Prop
  | neg : PrimOk .neg [.int] .int
  | not : PrimOk .not [.bool] .bool
  | add : PrimOk .add [.int, .int] .int
  | sub : PrimOk .sub [.int, .int] .int
  | mul : PrimOk .mul [.int, .int] .int
  | div : PrimOk .div [.int, .int] .int
  | lt : PrimOk .lt [.int, .int] .bool
  | eq : PrimOk .eq [.int, .int] .bool
  | concat : PrimOk .concat [.string, .string] .string
  | length {t} : PrimOk .length [.array t] .int
  | unsafeGet {t} : PrimOk .unsafeGet [.array t, .int] t
  | sharedMake {t} : PrimOk .sharedMake [t] (.shared t)
  | sharedGet {t} : PrimOk .sharedGet [.shared t] t
  | panic {t} : PrimOk .panic [.string] t

/-- What a value may be used for. -/
inductive Class where
  /-- Anything. For a function, `runs` says which of its parameters it only
  runs (`Mode.val`). -/
  | kept (runs : List Bool)
  /-- Only to be run before the call it is given to returns. -/
  | here
  deriving DecidableEq

/-- What an expression gives when nothing is said of it. -/
abbrev Class.plain : Class := .kept []

/-- The arguments a function takes that runs the parameters `runs`. -/
def takes : List Bool → List Ty → List (Class × Ty)
  | [], ps => ps.map (.plain, ·)
  | _ :: _, [] => []
  | b :: bs, p :: ps => (if b then .here else .plain, p) :: takes bs ps

/-- The parameters of such a function, as names in its body. -/
def params : List Bool → List Ty → Ctx
  | [], ps => ps.map Ty.mono
  | _ :: _, [] => []
  | b :: bs, p :: ps => ⟨[], p, if b then .here else .val []⟩ :: params bs ps

/-- `o`, given values of the types `ts`, gives one of the type `t`. -/
inductive OpOk (D : Decls) : Op → List (Class × Ty) → Ty → Prop
  /-- A closure may be given to be run on the spot only to a function known to
  do no more with it. -/
  | call {runs ps r} : OpOk D .call ((.kept runs, .fn ps r) :: takes runs ps) r
  /-- Calling a closure that is only to be run. -/
  | callHere {ps r} : OpOk D .call ((.here, .fn ps r) :: ps.map (.plain, ·)) r
  | tuple {ts} : OpOk D .tuple (ts.map (.plain, ·)) (.tuple ts)
  | array {ts t} : (∀ u ∈ ts, u = (.plain, t)) → OpOk D .array ts (.array t)
  | ctor {t k d pl as} : D t = some d → d.ctors[k]? = some pl → as.length = d.params →
      OpOk D (.ctor t k) (pl.map fun u => (.plain, u.subst (Ty.inst as))) (.named t as)
  | prim {p ts t} : PrimOk p ts t → OpOk D (.prim p) (ts.map (.plain, ·)) t
  /-- `Shared.update` runs its function on the spot. -/
  | sharedUpdate {t} : OpOk D (.prim .sharedUpdate) [(.plain, .shared t), (.here, .fn [t] t)] t

/-- `ChangeOk c t u`: `c` on a variable of type `t` takes a value of type `u`. -/
inductive ChangeOk : Change → Ty → Ty → Prop
  | assign {t} : ChangeOk .assign t t
  | push {t} : ChangeOk .push (.array t) t
  | setAt {t} : ChangeOk .setAt (.array t) (.tuple [.int, t])

/-! ## Expressions -/

/-- The two rules that this proof was made to look at, so that wrong ones can
be put in their place. -/
structure Rules where
  /-- When a `let` of the value `e` may be generic in the variables `vs`. -/
  generic : Ctx → List Nat → Expr → Prop
  /-- When a closure that is kept may change the variables `refs`. -/
  keeps : List Nat → Prop

/-- The rules of Hex. A `let` is generic only when its value computes nothing,
and only in variables that nothing around it has. A closure that is kept
changes no variable from outside. -/
def hexRules : Rules where
  generic Γ vs e := vs = [] ∨ (e.isConst ∧ ∀ a ∈ vs, ∀ s ∈ Γ, ¬ s.Free a)
  keeps refs := refs = []

/-- How a name is seen inside a closure of the class `c`; `shared` when the
closure changes it. A variable it only reads is, inside, the value it had. -/
def Mode.inside (c : Class) (shared : Bool) : Mode → Mode
  | .mutable => if shared then .mutable else .val []
  | .here => if c = .here then .here else .hidden
  | m => m

/-- The names in scope, inside a closure; `i` is the number of the first. -/
def Ctx.inside (c : Class) (refs : List Nat) (i : Nat) : Ctx → Ctx
  | [] => []
  | s :: Γ => { s with mode := s.mode.inside c (refs.contains i) } :: Ctx.inside c refs (i + 1) Γ

/-- `HasType D R Γ ρ c e t`: where the names `Γ` are in scope and the nearest
function returns `ρ`, the expression `e` gives a value of the type `t` that may
be used as `c` says. -/
inductive HasType (D : Decls) (R : Rules) : Ctx → Option Ty → Class → Expr → Ty → Prop
  | lit {Γ ρ l} : HasType D R Γ ρ .plain (.lit l) l.ty
  /-- A use of a name has its type, with one type in place of each variable
  the name is generic in. -/
  | var {Γ ρ i s runs σ} : Γ[i]? = some s → s.mode = .val runs → AgreeOff s.vars σ Ty.var →
      HasType D R Γ ρ (.kept runs) (.var i) (s.ty.subst σ)
  /-- The value a variable has now. -/
  | varMut {Γ ρ i s} : Γ[i]? = some s → s.mode = .mutable → HasType D R Γ ρ .plain (.var i) s.ty
  /-- A parameter that is only run can only be passed on to be run. -/
  | varHere {Γ ρ i s} : Γ[i]? = some s → s.mode = .here → HasType D R Γ ρ .here (.var i) s.ty
  /-- A closure that is kept. It may run the parameters `runs` only. -/
  | fn {Γ ρ n refs body runs ps r} : ps.length = n → R.keeps refs →
      HasType D R (params runs ps ++ Γ.inside .plain refs 0) (some r) .plain body r →
      HasType D R Γ ρ (.kept runs) (.fn n refs body) (.fn ps r)
  /-- A closure written where it is only run: it may change variables. -/
  | fnHere {Γ ρ n refs body ps r} : ps.length = n →
      HasType D R (ps.map Ty.mono ++ Γ.inside .here refs 0) (some r) .plain body r →
      HasType D R Γ ρ .here (.fn n refs body) (.fn ps r)
  /-- What may be used for anything may be run. -/
  | run {Γ ρ runs e t} : HasType D R Γ ρ (.kept runs) e t → HasType D R Γ ρ .here e t
  /-- Which parameters a function runs may be forgotten. -/
  | forget {Γ ρ runs e t} : HasType D R Γ ρ (.kept runs) e t → HasType D R Γ ρ .plain e t
  | op {Γ ρ o es t} {ts : List (Class × Ty)} : es.length = ts.length →
      (∀ (i : Nat) e c u, es[i]? = some e → ts[i]? = some (c, u) → HasType D R Γ ρ c e u) →
      OpOk D o ts t → HasType D R Γ ρ .plain (.op o es) t
  | ite {Γ ρ c a b t} : HasType D R Γ ρ .plain c .bool → HasType D R Γ ρ .plain a t →
      HasType D R Γ ρ .plain b t → HasType D R Γ ρ .plain (.ite c a b) t
  /-- Every arm fits the value, `bss i` being the types of the names of arm
  `i`; a guard is a `bool`; and the arms without a guard leave no case out. -/
  | switch {Γ ρ e u arms t} {bss : Nat → List Ty} : HasType D R Γ ρ .plain e u →
      (∀ (i : Nat) p g b, arms[i]? = some (p, g, b) → PatsOk D [p] [u] (bss i)) →
      (∀ (i : Nat) p g b, arms[i]? = some (p, some g, b) →
        HasType D R ((bss i).map Ty.mono ++ Γ) ρ .plain g .bool) →
      (∀ (i : Nat) p g b, arms[i]? = some (p, g, b) →
        HasType D R ((bss i).map Ty.mono ++ Γ) ρ .plain b t) →
      Covers D ((arms.filter (·.2.1.isNone)).map fun a => [a.1]) [u] →
      HasType D R Γ ρ .plain (.switch e arms) t
  /-- The pattern of a `let` always matches. -/
  | letIn {Γ ρ p e rest u vs t} {bs : List Ty} : HasType D R Γ ρ .plain e u →
      PatsOk D [p] [u] bs → Covers D [[p]] [u] → R.generic Γ vs e →
      HasType D R (bs.map (⟨vs, ·, .val []⟩) ++ Γ) ρ .plain rest t →
      HasType D R Γ ρ .plain (.letIn p e rest) t
  /-- `let f = (...) => ...`: what is known of its parameters is known of `f`. -/
  | letFn {Γ ρ n refs body rest runs u vs t} : HasType D R Γ ρ (.kept runs) (.fn n refs body) u →
      R.generic Γ vs (.fn n refs body) →
      HasType D R (⟨vs, u, .val runs⟩ :: Γ) ρ .plain rest t →
      HasType D R Γ ρ .plain (.letIn .var (.fn n refs body) rest) t
  /-- In their own bodies the functions have one type each; after that they
  are generic. Which parameters they run is known in both. -/
  | letRec {Γ ρ defs rest vs t} {ts : List (List Bool × Ty)} : defs.length = ts.length →
      (∀ (i : Nat) n b runs u, defs[i]? = some (n, b) → ts[i]? = some (runs, u) →
        HasType D R (ts.map (fun t => ⟨[], t.2, .val t.1⟩) ++ Γ) none (.kept runs) (.fn n [] b) u) →
      (∀ a ∈ vs, ∀ s ∈ Γ, ¬ s.Free a) →
      HasType D R (ts.map (fun t => ⟨vs, t.2, .val t.1⟩) ++ Γ) ρ .plain rest t →
      HasType D R Γ ρ .plain (.letRec defs rest) t
  /-- A variable has one type, and what it holds may be used for anything. -/
  | letMut {Γ ρ e rest u t} : HasType D R Γ ρ .plain e u →
      HasType D R (⟨[], u, .mutable⟩ :: Γ) ρ .plain rest t →
      HasType D R Γ ρ .plain (.letMut e rest) t
  | change {Γ ρ i s c e u} : Γ[i]? = some s → s.mode = .mutable → ChangeOk c s.ty u →
      HasType D R Γ ρ .plain e u → HasType D R Γ ρ .plain (.change i c e) .unit
  | while {Γ ρ c body t} : HasType D R Γ ρ .plain c .bool → HasType D R Γ ρ .plain body t →
      HasType D R Γ ρ .plain (.while c body) .unit
  /-- `return e` fits wherever a value is expected. -/
  | ret {Γ r e t} : HasType D R Γ (some r) .plain e r →
      HasType D R Γ (some r) .plain (.ret e) t

end HexCore
