import HexCore.Lists

/-!
# Types

As `crates/hex-types/src/types.rs` has them: a variable, or a constructor
with arguments. A function type `(p1, p2) => r` is `con fn [r, p1, p2]`.
-/

namespace HexCore

inductive TyCon where
  | unit | int | bool | string
  | tuple | fn | array | shared
  /-- A variant type the program declares, by its number. -/
  | named (id : Nat)
  deriving DecidableEq, Repr

inductive Ty where
  | var (a : Nat)
  | con (c : TyCon) (args : List Ty)
  deriving Repr

namespace Ty
abbrev unit : Ty := con .unit []
abbrev int : Ty := con .int []
abbrev bool : Ty := con .bool []
abbrev string : Ty := con .string []
abbrev tuple (ts : List Ty) : Ty := con .tuple ts
abbrev fn (ps : List Ty) (r : Ty) : Ty := con .fn (r :: ps)
abbrev array (t : Ty) : Ty := con .array [t]
abbrev shared (t : Ty) : Ty := con .shared [t]
abbrev named (id : Nat) (ts : List Ty) : Ty := con (.named id) ts

/-- Induction over types, with the statement for every argument. -/
theorem ind {P : Ty → Prop} (hv : ∀ a, P (var a))
    (hc : ∀ c args, (∀ t ∈ args, P t) → P (con c args)) : ∀ t, P t
  | var a => hv a
  | con c args => hc c args fun t _ => ind hv hc t

/-- `t` with the type `σ a` in place of each variable `a`. -/
def subst (σ : Nat → Ty) : Ty → Ty
  | var a => σ a
  | con c args => con c (args.map (subst σ))

/-- The variable `a` is in the type. -/
inductive Has (a : Nat) : Ty → Prop
  | var : Has a (var a)
  | con {c args t} : t ∈ args → Has a t → Has a (con c args)

mutual
/-- `Has`, computed. -/
def has (a : Nat) : Ty → Bool
  | var b => a = b
  | con _ args => anyHas a args
def anyHas (a : Nat) : List Ty → Bool
  | [] => false
  | t :: ts => has a t || anyHas a ts
end

mutual
theorem has_of {a} : ∀ {t}, Has a t → has a t
  | var b, h => by cases h; simp [has]
  | con c args, h => by
    cases h with
    | con m h => simpa [has] using anyHas_of m h
theorem anyHas_of {a u} : ∀ {ts : List Ty}, u ∈ ts → Has a u → anyHas a ts
  | t :: ts, m, h => by
    simp only [List.mem_cons] at m
    simp only [anyHas, Bool.or_eq_true]
    rcases m with rfl | m
    · exact .inl (has_of h)
    · exact .inr (anyHas_of m h)
end

theorem subst_congr {σ θ : Nat → Ty} : ∀ t, (∀ a, Has a t → σ a = θ a) → subst σ t = subst θ t := by
  refine ind ?_ ?_
  · intro a h; simpa [subst] using h a .var
  · intro c args ih h
    simp only [subst, con.injEq, true_and]
    exact List.map_congr_left fun t ht => ih t ht fun a ha => h a (.con ht ha)

theorem subst_subst (σ θ : Nat → Ty) :
    ∀ t, subst θ (subst σ t) = subst (fun a => subst θ (σ a)) t := by
  refine ind ?_ ?_
  · intro a; simp [subst]
  · intro c args ih
    simp only [subst, List.map_map, con.injEq, true_and]
    exact List.map_congr_left fun t ht => ih t ht

theorem subst_var : ∀ t, subst var t = t := by
  refine ind ?_ ?_
  · intro a; simp [subst]
  · intro c args ih
    simp only [subst, con.injEq, true_and]
    conv => rhs; rw [← List.map_id args]
    exact List.map_congr_left fun t ht => ih t ht

/-- The arguments `ts` of a declared type in place of its parameters, which
are the variables 0, 1, ... of the declaration. -/
def inst (ts : List Ty) (a : Nat) : Ty := ts.getD a unit

theorem subst_inst (θ : Nat → Ty) (ts : List Ty) (t : Ty) :
    subst θ (subst (inst ts) t) = subst (inst (ts.map (subst θ))) t := by
  rw [subst_subst]
  apply subst_congr
  intro a _
  simp only [inst, List.getD_eq_getElem?_getD, List.getElem?_map]
  cases ts[a]? <;> simp [subst]

end Ty

/-- How a name may be used. -/
inductive Mode where
  /-- A value. For a function declared by name, `runs` says for each parameter
  whether the function only runs a closure given there, on the spot; for any
  other value it is `[]`, which promises nothing. -/
  | val (runs : List Bool)
  /-- A `let mut` variable. -/
  | mutable
  /-- A parameter that the function only runs: it can be called, and given to
  another function that only runs it, and nothing else. -/
  | here
  /-- Out of reach: a `here` name inside a closure that is kept. -/
  | hidden
  deriving DecidableEq

/-- The type of a name: `ty`, generic in the variables `vars`
(`Scheme` in `types.rs`). -/
structure Scheme where
  vars : List Nat
  ty : Ty
  mode : Mode := .val []

/-- A name with one type. -/
abbrev Ty.mono (t : Ty) : Scheme := ⟨[], t, .val []⟩

/-- `a` is a variable of the scheme that it is not generic in. -/
def Scheme.Free (a : Nat) (s : Scheme) : Prop := a ∉ s.vars ∧ Ty.Has a s.ty

theorem Scheme.not_free {a : Nat} {s : Scheme} (h : (s.vars.contains a || !s.ty.has a) = true) :
    ¬ s.Free a := by
  rintro ⟨m, k⟩
  simp only [Bool.or_eq_true, List.contains_iff_mem, Bool.not_eq_true'] at h
  rcases h with h | h
  · exact m h
  · rw [Ty.has_of k] at h; cases h

/-- The names in scope, the innermost first: a name is its index. -/
abbrev Ctx := List Scheme

/-- `σ` and `θ` differ at most in the variables `vs`. -/
def AgreeOff (vs : List Nat) (σ θ : Nat → Ty) : Prop := ∀ a, a ∉ vs → σ a = θ a

/-- A declared variant type: how many parameters it has, and what each of
its constructors holds. -/
structure Decl where
  params : Nat
  ctors : List (List Ty)

/-- The types a program declares. -/
abbrev Decls := Nat → Option Decl

end HexCore
