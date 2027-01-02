import HexCore.Counts.Heap

/-!
# The rules of counting

`Balanced S B O c`: in the block `c`, every reference is used up exactly
once. `O` are the variables that own a reference, one entry for each they
own; `B` those that are borrowed. `S` says of each function which of its
parameters it takes over.

These are the rules the header of `crates/hex-codegen/src/rc.rs` states in
words. They ask nothing about *where* an `inc` or `dec` is, only that the
sum is right; `Insert.lean` puts them where that file does.
-/

namespace HexCore.Counts

/-- Those of `xs` that the function takes over (`m = true`) or borrows. -/
def pick {α} (m : Bool) : List Bool → List α → List α
  | b :: bs, x :: xs => if b = m then x :: pick m bs xs else pick m bs xs
  | _, _ => []

/-- Which parameters each function owns. -/
abbrev Sigs := Nat → Option (List Bool)

def sigs (P : Prog) : Sigs := fun f => P[f]?.map (·.owned)

def Sigs.args (S : Sigs) (m : Bool) (f : Nat) (ys : List Name) : List Name :=
  match S f with
  | some bs => pick m bs ys
  | none => []

/-- The variables whose reference is taken over. -/
def Rhs.takes (S : Sigs) : Rhs → List Name
  | .new _ ys => ys
  | .set y _ z => [y, z]
  | .push y z => [y, z]
  | .call f ys => S.args true f ys
  | .int _ | .add _ _ | .get _ _ | .peek _ _ => []

/-- The variables that are only read. -/
def Rhs.lends (S : Sigs) : Rhs → List Name
  | .add y z => [y, z]
  | .get y i | .peek y i => [y, i]
  | .set _ i _ => [i]
  | .call f ys => S.args false f ys
  | .int _ | .new _ _ | .push _ _ => []

/-- A call gives each parameter an argument. -/
def Rhs.fits (S : Sigs) : Rhs → Prop
  | .call f ys => (S f).map (·.length) = some ys.length
  | _ => True

def Rhs.isPeek : Rhs → Bool
  | .peek _ _ => true
  | _ => false

inductive Balanced (S : Sigs) : List Name → List Name → Code → Prop where
  /-- Only the result is left. -/
  | ret {B x} : Balanced S B [x] (.ret x)
  | inc {B O x k} : x ∈ B ++ O → Balanced S B (x :: O) k → Balanced S B O (.inc x k)
  | dec {B O O' x k} : O.Perm (x :: O') → Balanced S B O' k → Balanced S B O (.dec x k)
  /-- What is taken over is gone; what is read must be there besides. -/
  | set {B O O' x r k} : r.isPeek = false → r.fits S → O.Perm (r.takes S ++ O') →
      (∀ y ∈ r.lends S, y ∈ B ++ O') → x ∉ B ++ O' →
      Balanced S B (x :: O') k → Balanced S B O (.set x r k)
  /-- What is read from a borrowed variable is borrowed. -/
  | peek {B O x y i k} : y ∈ B → i ∈ B ++ O → x ∉ B ++ O →
      Balanced S (x :: B) O k → Balanced S B O (.set x (.peek y i) k)
  | test {B O x t a b} : x ∈ B ++ O → Balanced S B O a → Balanced S B O b →
      Balanced S B O (.test x t a b)
  /-- The inner block may read what is kept for later. -/
  | block {B O O₁ O₂ x c k} : O.Perm (O₁ ++ O₂) → Balanced S (O₂ ++ B) O₁ c → x ∉ B ++ O₂ →
      Balanced S B (x :: O₂) k → Balanced S B O (.block x c k)

/-- The parameters of a function that it owns, or borrows. -/
def Fun.params (g : Fun) (m : Bool) : List Name := pick m g.owned (List.range g.owned.length)

/-- Every function uses up what it owns. -/
def Prog.Balanced (P : Prog) : Prop :=
  ∀ g ∈ P, HexCore.Counts.Balanced (sigs P) (g.params false) (g.params true) g.body

theorem pick_map {α β} (f : α → β) (m : Bool) :
    ∀ (bs : List Bool) (xs : List α), pick m bs (xs.map f) = (pick m bs xs).map f
  | [], _ | _ :: _, [] => by simp [pick]
  | b :: bs, x :: xs => by simp only [List.map_cons, pick, pick_map f m bs xs]; split <;> simp

theorem mem_of_pick {α} {m : Bool} {x : α} :
    ∀ {bs : List Bool} {xs : List α}, x ∈ pick m bs xs → x ∈ xs
  | [], _, h | _ :: _, [], h => by simp [pick] at h
  | b :: bs, y :: xs, h => by
    simp only [pick] at h
    split at h
    · rcases List.mem_cons.1 h with e | h
      · simp [e]
      · exact List.mem_cons_of_mem _ (mem_of_pick h)
    · exact List.mem_cons_of_mem _ (mem_of_pick h)

theorem mem_pick {α} {x : α} :
    ∀ {bs : List Bool} {xs : List α}, bs.length = xs.length → x ∈ xs →
      x ∈ pick true bs xs ++ pick false bs xs
  | [], _ :: _, l, _ => by simp at l
  | _, [], _, h => by simp at h
  | b :: bs, y :: xs, l, h => by
    rcases List.mem_cons.1 h with e | h
    · subst e; cases b <;> simp [pick]
    · have := mem_pick (bs := bs) (by simpa using l) h
      simp only [List.mem_append] at this
      cases b <;> simp only [pick, List.mem_append] <;> rcases this with t | t <;> simp [t]

theorem args_range {α} (d : α) (xs : List α) : (List.range xs.length).map (args d xs) = xs := by
  apply List.ext_getElem?
  intro i
  rw [List.getElem?_map]
  by_cases h : i < xs.length
  · simp [args, h]
  · simp [h]

end HexCore.Counts
