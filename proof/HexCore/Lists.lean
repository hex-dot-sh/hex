/-!
# Two lists side by side

`All2 P xs ys`: the lists are equally long and `P` holds of each pair. The
rules of the proof write this out (a length and a statement for each index),
so that Lean sees them as plain inductive definitions; the lemmas here put
the two halves together again.
-/

namespace HexCore

def All2 {α β} (P : α → β → Prop) (xs : List α) (ys : List β) : Prop :=
  xs.length = ys.length ∧ ∀ (i : Nat) x y, xs[i]? = some x → ys[i]? = some y → P x y

namespace All2
variable {α β γ : Type _} {P Q : α → β → Prop}

theorem nil : All2 P [] [] := ⟨rfl, by simp⟩

theorem cons {x y xs ys} (h : P x y) (t : All2 P xs ys) : All2 P (x :: xs) (y :: ys) := by
  refine ⟨by simp [t.1], ?_⟩
  intro i a b ha hb
  cases i with
  | zero => simp at ha hb; subst ha hb; exact h
  | succ i => exact t.2 i a b (by simpa using ha) (by simpa using hb)

theorem cons_inv {x xs ys} (h : All2 P (x :: xs) ys) :
    ∃ y ys', ys = y :: ys' ∧ P x y ∧ All2 P xs ys' := by
  cases ys with
  | nil => exact absurd h.1 (by simp)
  | cons y ys =>
    refine ⟨y, ys, rfl, h.2 0 x y rfl rfl, by simpa using h.1, ?_⟩
    intro i a b ha hb
    exact h.2 (i + 1) a b (by simpa using ha) (by simpa using hb)

theorem cons_inv_right {y xs ys} (h : All2 P xs (y :: ys)) :
    ∃ x xs', xs = x :: xs' ∧ P x y ∧ All2 P xs' ys := by
  cases xs with
  | nil => exact absurd h.1 (by simp)
  | cons x xs =>
    obtain ⟨_, _, e, p, t⟩ := h.cons_inv
    cases e
    exact ⟨x, xs, rfl, p, t⟩

theorem nil_left {ys} (h : All2 P [] ys) : ys = [] := by
  cases ys with
  | nil => rfl
  | cons => exact absurd h.1 (by simp)

theorem nil_right {xs} (h : All2 P xs []) : xs = [] := by
  cases xs with
  | nil => rfl
  | cons => exact absurd h.1 (by simp)

theorem append {xs ys xs' ys'} (h : All2 P xs ys) (t : All2 P xs' ys') :
    All2 P (xs ++ xs') (ys ++ ys') := by
  induction xs generalizing ys with
  | nil => rw [h.nil_left]; exact t
  | cons x xs ih =>
    obtain ⟨y, ys, rfl, p, r⟩ := h.cons_inv
    exact cons p (ih r)

/-- The left list, cut where the right one is. -/
theorem split {xs ys ys'} (h : All2 P xs (ys ++ ys')) :
    ∃ l r, xs = l ++ r ∧ All2 P l ys ∧ All2 P r ys' := by
  induction ys generalizing xs with
  | nil => exact ⟨[], xs, rfl, nil, h⟩
  | cons y ys ih =>
    obtain ⟨x, xs, rfl, p, t⟩ := cons_inv_right h
    obtain ⟨l, r, rfl, hl, hr⟩ := ih t
    exact ⟨x :: l, r, rfl, cons p hl, hr⟩

theorem mono {xs ys} (h : All2 P xs ys) (f : ∀ x y, P x y → Q x y) : All2 Q xs ys :=
  ⟨h.1, fun i x y hx hy => f x y (h.2 i x y hx hy)⟩

theorem map_right {xs : List α} {ys : List γ} {f : γ → β} :
    All2 P xs (ys.map f) ↔ All2 (fun x y => P x (f y)) xs ys := by
  constructor
  · rintro ⟨h, k⟩
    exact ⟨by simpa using h, fun i x y hx hy => k i x (f y) hx (by simp [hy])⟩
  · rintro ⟨h, k⟩
    refine ⟨by simpa using h, fun i x y hx hy => ?_⟩
    simp only [List.getElem?_map, Option.map_eq_some_iff] at hy
    obtain ⟨z, hz, rfl⟩ := hy
    exact k i x z hx hz

theorem map_left {xs : List γ} {ys : List β} {f : γ → α} :
    All2 P (xs.map f) ys ↔ All2 (fun x y => P (f x) y) xs ys := by
  constructor
  · rintro ⟨h, k⟩
    exact ⟨by simpa using h, fun i x y hx hy => k i (f x) y (by simp [hx]) hy⟩
  · rintro ⟨h, k⟩
    refine ⟨by simpa using h, fun i x y hx hy => ?_⟩
    simp only [List.getElem?_map, Option.map_eq_some_iff] at hx
    obtain ⟨z, hz, rfl⟩ := hx
    exact k i z y hz hy

theorem get_right {xs ys y} {i : Nat} (h : All2 P xs ys) (e : ys[i]? = some y) :
    ∃ x, xs[i]? = some x ∧ P x y := by
  have : i < xs.length := by
    rw [h.1]; exact (List.getElem?_eq_some_iff.mp e).1
  exact ⟨xs[i], by simp [this], h.2 i _ _ (by simp [this]) e⟩

theorem get_left {xs ys x} {i : Nat} (h : All2 P xs ys) (e : xs[i]? = some x) :
    ∃ y, ys[i]? = some y ∧ P x y := by
  have : i < ys.length := by
    rw [← h.1]; exact (List.getElem?_eq_some_iff.mp e).1
  exact ⟨ys[i], by simp [this], h.2 i _ _ e (by simp [this])⟩

/-- Changing one element on the left. -/
theorem set {xs ys x y} {i : Nat} (h : All2 P xs ys) (e : ys[i]? = some y) (p : P x y) :
    All2 P (xs.set i x) ys := by
  refine ⟨by simpa using h.1, fun j a b ha hb => ?_⟩
  by_cases ij : i = j
  · subst ij
    rw [e] at hb; cases hb
    rw [List.getElem?_set] at ha
    split at ha
    · split at ha
      · cases ha; exact p
      · cases ha
    · contradiction
  · rw [List.getElem?_set_ne ij] at ha
    exact h.2 j a b ha hb

/-- A list on the right for one on the left, if each element has one. -/
theorem choose {xs : List α} (h : ∀ x ∈ xs, ∃ y, P x y) : ∃ ys, All2 P xs ys := by
  induction xs with
  | nil => exact ⟨[], nil⟩
  | cons x xs ih =>
    obtain ⟨y, p⟩ := h x (by simp)
    obtain ⟨ys, t⟩ := ih fun z hz => h z (by simp [hz])
    exact ⟨y :: ys, cons p t⟩

end All2
end HexCore
