import HexCore.Machine

/-!
# The rules

`HasType D R Γ ρ e τ`: in a program that declares the types `D`, where the
names `Γ` are in scope and the nearest function returns `ρ`, the expression
`e` has the type `τ`. `R` is the rule for when a `let` is generic, so that
the same definition states the right rule (`letRule`) and wrong ones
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
  | sharedUpdate {t} : PrimOk .sharedUpdate [.shared t, .fn [t] t] t
  | panic {t} : PrimOk .panic [.string] t

/-- `o`, given values of the types `ts`, gives one of the type `t`. -/
inductive OpOk (D : Decls) : Op → List Ty → Ty → Prop
  | call {ps r} : OpOk D .call (.fn ps r :: ps) r
  | tuple {ts} : OpOk D .tuple ts (.tuple ts)
  | array {ts t} : (∀ u ∈ ts, u = t) → OpOk D .array ts (.array t)
  | ctor {t k d pl as} : D t = some d → d.ctors[k]? = some pl → as.length = d.params →
      OpOk D (.ctor t k) (pl.map (Ty.subst (Ty.inst as))) (.named t as)
  | prim {p ts t} : PrimOk p ts t → OpOk D (.prim p) ts t

/-! ## Expressions -/

/-- When a `let` of the value `e` may be generic in the variables `vs`. -/
abbrev LetRule := Ctx → List Nat → Expr → Prop

/-- The rule of Hex: only when the value computes nothing, and only in
variables that nothing around it has. -/
def letRule : LetRule := fun Γ vs e =>
  vs = [] ∨ (e.isConst ∧ ∀ a ∈ vs, ∀ s ∈ Γ, ¬ s.Free a)

inductive HasType (D : Decls) (R : LetRule) : Ctx → Option Ty → Expr → Ty → Prop
  | lit {Γ ρ l} : HasType D R Γ ρ (.lit l) l.ty
  /-- A use of a name has its type, with one type in place of each variable
  the name is generic in. -/
  | var {Γ ρ i s σ} : Γ[i]? = some s → AgreeOff s.vars σ Ty.var →
      HasType D R Γ ρ (.var i) (s.ty.subst σ)
  | fn {Γ ρ n body ps r} : ps.length = n →
      HasType D R (ps.map Ty.mono ++ Γ) (some r) body r →
      HasType D R Γ ρ (.fn n body) (.fn ps r)
  | op {Γ ρ o es ts t} : es.length = ts.length →
      (∀ (i : Nat) e u, es[i]? = some e → ts[i]? = some u → HasType D R Γ ρ e u) →
      OpOk D o ts t → HasType D R Γ ρ (.op o es) t
  | ite {Γ ρ c a b t} : HasType D R Γ ρ c .bool → HasType D R Γ ρ a t → HasType D R Γ ρ b t →
      HasType D R Γ ρ (.ite c a b) t
  /-- Every arm fits the value, `bss i` being the types of the names of arm
  `i`; a guard is a `bool`; and the arms without a guard leave no case out. -/
  | switch {Γ ρ e u arms t} {bss : Nat → List Ty} : HasType D R Γ ρ e u →
      (∀ (i : Nat) p g b, arms[i]? = some (p, g, b) → PatsOk D [p] [u] (bss i)) →
      (∀ (i : Nat) p g b, arms[i]? = some (p, some g, b) →
        HasType D R ((bss i).map Ty.mono ++ Γ) ρ g .bool) →
      (∀ (i : Nat) p g b, arms[i]? = some (p, g, b) →
        HasType D R ((bss i).map Ty.mono ++ Γ) ρ b t) →
      Covers D ((arms.filter (·.2.1.isNone)).map fun a => [a.1]) [u] →
      HasType D R Γ ρ (.switch e arms) t
  /-- The pattern of a `let` always matches. -/
  | letIn {Γ ρ p e rest u vs t} {bs : List Ty} : HasType D R Γ ρ e u → PatsOk D [p] [u] bs →
      Covers D [[p]] [u] → R Γ vs e →
      HasType D R (bs.map (Scheme.mk vs) ++ Γ) ρ rest t →
      HasType D R Γ ρ (.letIn p e rest) t
  /-- In their own bodies the functions have one type each; after that they
  are generic. -/
  | letRec {Γ ρ defs rest vs t} {ts : List Ty} : defs.length = ts.length →
      (∀ (i : Nat) n b u, defs[i]? = some (n, b) → ts[i]? = some u →
        HasType D R (ts.map Ty.mono ++ Γ) none (.fn n b) u) →
      (∀ a ∈ vs, ∀ s ∈ Γ, ¬ s.Free a) →
      HasType D R (ts.map (Scheme.mk vs) ++ Γ) ρ rest t →
      HasType D R Γ ρ (.letRec defs rest) t
  /-- `return e` fits wherever a value is expected. -/
  | ret {Γ r e t} : HasType D R Γ (some r) e r → HasType D R Γ (some r) (.ret e) t

end HexCore
