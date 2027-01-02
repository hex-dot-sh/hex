import HexCore.Counts.Heap

/-!
# What holds of the heap at every step

`Good H R`: the count of every object is the number of references to it, from
`R` (all that the running functions own) and from other objects; whatever is
referred to is there; and no object is inside itself. The lemmas say that
each step on the heap keeps this, and leaves alone (`Keeps`) all that the
rest of the program can reach.
-/

namespace HexCore.Counts

/-- `Rep H t w`: the word `w` on the heap `H` stands for the tree `t`. -/
inductive Rep (H : Heap) : Tree → Word → Prop where
  | int (n : Int) : Rep H (.int n) (.int n)
  | node {l : Nat} {o : Obj} {ts : List Tree} :
      H.at l = some o → ts.length = o.fields.length →
      (∀ (i : Nat) t w, ts[i]? = some t → o.fields[i]? = some w → Rep H t w) →
      Rep H (.node o.tag ts) (.ref l)

/-- What can be reached from `R`. -/
inductive Reach (H : Heap) (R : List Word) : Word → Prop where
  | root {w} : w ∈ R → Reach H R w
  | field {l o w} : Reach H R (.ref l) → H.at l = some o → w ∈ o.fields → Reach H R w

/-- All that can be reached from `R` is still there and holds what it held. -/
def Keeps (R : List Word) (H H' : Heap) : Prop :=
  ∀ l o, Reach H R (.ref l) → H.at l = some o → ∃ c, H'.at l = some { o with count := c }

structure Good (H : Heap) (R : List Word) : Prop where
  count : ∀ l o, H.at l = some o → o.count = (R ++ H.held).count (.ref l) ∧ 0 < o.count
  alive : ∀ l, .ref l ∈ R ++ H.held → ∃ o, H.at l = some o
  tree : ∀ l o, H.at l = some o → ∃ t, Rep H t (.ref l)

/-! ## The heap as a list -/

theorem Heap.at_lt {H : Heap} {l o} (h : H.at l = some o) : l < H.length := by
  unfold Heap.at at h
  by_cases c : l < H.length
  · exact c
  · rw [List.getElem?_eq_none (by omega)] at h; simp at h

theorem Heap.at_put {H : Heap} {l} (x : Option Obj) (l' : Nat) (h : l < H.length) :
    (H.put l x).at l' = if l' = l then x else H.at l' := by
  unfold Heap.at Heap.put
  rw [List.getElem?_set]
  by_cases c : l = l'
  · subst c; simp [h]
  · have : ¬ l' = l := fun e => c e.symm
    simp [c, this]

theorem Heap.put_put (H : Heap) (l x y) : (H.put l x).put l y = H.put l y := by
  simp [Heap.put]

theorem Heap.held_split : ∀ {H : Heap} {l o}, H.at l = some o →
    H.held.Perm (o.fields ++ (H.put l none).held)
  | [], l, o, h => by simp [Heap.at] at h
  | x :: H, 0, o, h => by
    simp [Heap.at] at h; subst h; simp [Heap.held, Heap.put]
  | x :: H, l + 1, o, h => by
    have ih := Heap.held_split (H := H) (l := l) (o := o) (by simpa [Heap.at] using h)
    have e : Heap.held (x :: H) = Heap.held [x] ++ Heap.held H := by simp [Heap.held]
    have e' : Heap.held (Heap.put (x :: H) (l + 1) none) = Heap.held [x] ++ Heap.held (Heap.put H l none) := by
      simp [Heap.held, Heap.put]
    rw [e, e']
    refine (ih.append_left _).trans ?_
    rw [← List.append_assoc, ← List.append_assoc]
    exact List.perm_append_comm.append_right _

theorem Heap.held_put {H : Heap} {l} (o : Obj) (h : l < H.length) :
    (H.put l (some o)).held.Perm (o.fields ++ (H.put l none).held) := by
  have := Heap.held_split (H := H.put l (some o)) (l := l) (o := o) (by simp [Heap.at_put _ _ h])
  rwa [Heap.put_put] at this

theorem Heap.mem_held {H : Heap} {l o w} (h : H.at l = some o) (m : w ∈ o.fields) : w ∈ H.held :=
  (Heap.held_split h).mem_iff.2 (List.mem_append_left _ m)

theorem Heap.held_by {H : Heap} {w} (m : w ∈ H.held) : ∃ l o, H.at l = some o ∧ w ∈ o.fields := by
  simp only [Heap.held, List.mem_flatMap] at m
  obtain ⟨x, mx, m⟩ := m
  cases x with
  | none => simp at m
  | some o =>
    obtain ⟨l, e⟩ := List.mem_iff_getElem?.1 mx
    exact ⟨l, o, by simp [Heap.at, e], m⟩

theorem Heap.at_new_old {H : Heap} {l o} (x : Option Obj) (h : H.at l = some o) :
    Heap.at (H ++ [x]) l = some o := by
  have := Heap.at_lt h
  unfold Heap.at at *
  rwa [List.getElem?_append_left this]

theorem Heap.at_new (H : Heap) (x : Option Obj) : Heap.at (H ++ [x]) H.length = x := by
  simp [Heap.at]

theorem Heap.at_length (H : Heap) : H.at H.length = none := by simp [Heap.at]

theorem Heap.at_new_inv {H : Heap} {l o x} (h : Heap.at (H ++ [x]) l = some o) :
    H.at l = some o ∨ (l = H.length ∧ x = some o) := by
  by_cases c : l < H.length
  · left; unfold Heap.at at *; rwa [List.getElem?_append_left c] at h
  · have := Heap.at_lt h
    have e : l = H.length := by simp at this; omega
    subst e; rw [Heap.at_new] at h; exact .inr ⟨rfl, h⟩

/-! ## Reaching -/

theorem Reach.mem {H R w} (h : Reach H R w) : w ∈ R ++ H.held := by
  cases h with
  | root m => exact List.mem_append_left _ m
  | field _ a m => exact List.mem_append_right _ (Heap.mem_held a m)

theorem Reach.through {H R R' w} (h : Reach H R w) (f : ∀ w ∈ R, Reach H R' w) :
    Reach H R' w := by
  induction h with
  | root m => exact f _ m
  | field _ a m ih => exact .field ih a m

theorem Reach.mono {H R R' w} (h : Reach H R w) (f : ∀ w ∈ R, w ∈ R') : Reach H R' w :=
  h.through fun w m => .root (f w m)

theorem Keeps.refl (R H) : Keeps R H H := fun _ o _ a => ⟨o.count, a⟩

theorem Keeps.through {R R' H H'} (h : Keeps R' H H') (f : ∀ w ∈ R, Reach H R' w) :
    Keeps R H H' := fun l o r a => h l o (r.through f) a

theorem Keeps.mono {R R' H H'} (h : Keeps R' H H') (f : ∀ w ∈ R, w ∈ R') : Keeps R H H' :=
  h.through fun w m => .root (f w m)

theorem Keeps.reach {R H H' w} (h : Keeps R H H') (r : Reach H R w) : Reach H' R w := by
  induction r with
  | root m => exact .root m
  | field r a m ih =>
    obtain ⟨c, a'⟩ := h _ _ r a
    exact .field ih a' m

theorem Keeps.trans {R H H' H''} (h : Keeps R H H') (h' : Keeps R H' H'') : Keeps R H H'' := by
  intro l o r a
  obtain ⟨c, a'⟩ := h l o r a
  obtain ⟨c', a''⟩ := h' l _ (h.reach r) a'
  exact ⟨c', a''⟩

theorem Keeps.rep {R H H' t w} (h : Keeps R H H') (p : Rep H t w) :
    Reach H R w → Rep H' t w := by
  induction p with
  | int n => exact fun _ => .int n
  | @node l o ts a len _ ih =>
    intro r
    obtain ⟨c, a'⟩ := h _ _ r a
    exact Rep.node (o := { o with count := c }) a' len fun i t w e e' =>
      ih i t w e e' (.field r a (List.mem_of_getElem? e'))

/-- Only the object at `l` is changed, and `R` does not reach it. -/
theorem Keeps.put {R H l x} (h : l < H.length) (n : ¬ Reach H R (.ref l)) :
    Keeps R H (H.put l x) := by
  intro l' o r a
  have : l' ≠ l := fun e => n (e ▸ r)
  exact ⟨o.count, by simp [Heap.at_put _ _ h, this, a]⟩

/-- Only the count of the object at `l` is changed. -/
theorem Keeps.recount {R H l o} (a : H.at l = some o) (c : Nat) :
    Keeps R H (H.put l (some { o with count := c })) := by
  intro l' o' _ a'
  by_cases e : l' = l
  · subst e; rw [a] at a'; cases a'
    exact ⟨c, by simp [Heap.at_put _ _ (Heap.at_lt a)]⟩
  · exact ⟨o'.count, by simp [Heap.at_put _ _ (Heap.at_lt a), e, a']⟩

theorem Keeps.new {R H} (x : Option Obj) : Keeps R H (H ++ [x]) :=
  fun _ o _ a => ⟨o.count, Heap.at_new_old x a⟩

/-! ## Good heaps -/

theorem Good.perm {H R R'} (g : Good H R) (p : R.Perm R') : Good H R' where
  count l o a := by
    have := g.count l o a
    rwa [(p.append_right H.held).count_eq] at this
  alive l m := g.alive l ((p.append_right H.held).mem_iff.2 m)
  tree := g.tree

/-- A number is no reference. -/
theorem Good.int {H R n} : Good H (.int n :: R) ↔ Good H R := by
  constructor <;> intro g <;> refine ⟨fun l o a => ?_, fun l m => ?_, g.tree⟩
  · simpa [List.count_cons] using g.count l o a
  · exact g.alive l (by simpa using m)
  · simpa [List.count_cons] using g.count l o a
  · exact g.alive l (by simpa using m)

theorem Good.has_tree {H R w} (g : Good H R) (m : w ∈ R ++ H.held) : ∃ t, Rep H t w := by
  cases w with
  | int n => exact ⟨_, .int n⟩
  | ref l => obtain ⟨o, a⟩ := g.alive l m; exact g.tree l o a

theorem Good.recount {H R R' l o} (g : Good H R) (a : H.at l = some o) (c : Nat)
    (e : c = (R' ++ H.held).count (.ref l)) (pos : 0 < c)
    (others : ∀ l', l' ≠ l → (R' ++ H.held).count (.ref l') = (R ++ H.held).count (.ref l')) :
    Good (H.put l (some { o with count := c })) R' := by
  have lt := Heap.at_lt a
  have p : (H.put l (some { o with count := c })).held.Perm H.held :=
    (Heap.held_put _ lt).trans (Heap.held_split a).symm
  refine ⟨fun l' o' a' => ?_, fun l' m => ?_, fun l' o' a' => ?_⟩
  · rw [(p.append_left R').count_eq]
    rw [Heap.at_put _ _ lt] at a'
    by_cases c' : l' = l
    · subst c'; simp at a'; subst a'; exact ⟨e, pos⟩
    · rw [others l' c']; simp [c'] at a'; exact g.count l' o' a'
  · rw [Heap.at_put _ _ lt]
    by_cases c' : l' = l
    · simp [c']
    · simp only [c', ite_false]
      refine g.alive l' (List.count_pos_iff.1 ?_)
      rw [← others l' c']
      exact List.count_pos_iff.2 ((p.append_left R').mem_iff.1 m)
  · have : ∃ o, H.at l' = some o := by
      rw [Heap.at_put _ _ lt] at a'
      by_cases c' : l' = l
      · exact ⟨o, c' ▸ a⟩
      · exact ⟨o', by simpa [c'] using a'⟩
    obtain ⟨o'', a''⟩ := this
    obtain ⟨t, r⟩ := g.tree l' o'' a''
    exact ⟨t, (Keeps.recount (R := [.ref l']) a c).rep r (.root (by simp))⟩

theorem inc_ok {H R w} (g : Good H R) (m : w ∈ R ++ H.held) :
    ∃ H', Counted.inc H w = some H' ∧ Good H' (w :: R) ∧ ∀ Q, Keeps Q H H' := by
  cases w with
  | int n => exact ⟨H, rfl, Good.int.2 g, fun Q => Keeps.refl Q H⟩
  | ref l =>
    obtain ⟨o, a⟩ := g.alive l m
    refine ⟨H.put l (some { o with count := o.count + 1 }), by simp [Counted.inc, a], ?_,
      fun Q => Keeps.recount a _⟩
    refine g.recount a _ ?_ (by omega) fun l' n => ?_
    · have := (g.count l o a).1
      simp [this]
    · have : ¬ l = l' := fun e => n e.symm
      simp [this]

theorem incAll_ok {R} : ∀ {ws H}, Good H R → (∀ w ∈ ws, w ∈ H.held) →
    ∃ H', Counted.incAll H ws = some H' ∧ Good H' (ws ++ R) ∧ ∀ Q, Keeps Q H H'
  | [], H, g, _ => ⟨H, rfl, g, fun Q => Keeps.refl Q H⟩
  | w :: ws, H, g, m => by
    have back : ∀ {H H' : Heap}, (∀ Q, Keeps Q H H') → ∀ w, w ∈ H.held → w ∈ H'.held := by
      intro H H' k w m
      obtain ⟨l, o, a, m⟩ := Heap.held_by m
      obtain ⟨c, a'⟩ := k [.ref l] l o (.root (by simp)) a
      exact Heap.mem_held a' m
    obtain ⟨H1, e1, g1, k1⟩ := inc_ok g (List.mem_append_right _ (m w (by simp)))
    obtain ⟨H2, e2, g2, k2⟩ := incAll_ok (ws := ws) g1 fun w' m' =>
      back k1 _ (m w' (by simp [m']))
    exact ⟨H2, by simp [Counted.incAll, e1, e2], g2.perm List.perm_middle,
      fun Q => (k1 Q).trans (k2 Q)⟩

/-- An object that is held once, by a root, is reached from nowhere else. -/
theorem Good.alone {H R l o} (g : Good H (.ref l :: R)) (a : H.at l = some o) (one : o.count = 1) :
    .ref l ∉ R ++ H.held := by
  have := (g.count l o a).1
  rw [one, List.cons_append, List.count_cons_self] at this
  exact List.count_eq_zero.1 (by omega)

theorem release_ok {R} : ∀ {n ws H}, Good H (ws ++ R) → ws.length + H.held.length ≤ n →
    ∃ H', Counted.release n ws H = some H' ∧ Good H' R ∧ Keeps R H H'
  | n, [], H, g, _ => ⟨H, by cases n <;> rfl, g, Keeps.refl R H⟩
  | 0, _ :: _, _, _, le => by simp at le
  | n + 1, .int k :: ws, H, g, le => by
    obtain ⟨H', e, g', k'⟩ := release_ok (n := n) (Good.int.1 g) (by simp at le; omega)
    exact ⟨H', by simpa [Counted.release] using e, g', k'⟩
  | n + 1, .ref l :: ws, H, g, le => by
    obtain ⟨o, a⟩ := g.alive l (by simp)
    have lt := Heap.at_lt a
    by_cases one : o.count = 1
    · have al := Good.alone g a one
      have split := Heap.held_split a
      have nr : ¬ Reach H (ws ++ R) (.ref l) := fun r => al r.mem
      have k0 : Keeps (ws ++ R) H (H.put l none) := Keeps.put lt nr
      have g1 : Good (H.put l none) ((o.fields ++ ws) ++ R) := by
        have p : ((ws ++ R) ++ H.held).Perm (((o.fields ++ ws) ++ R) ++ (H.put l none).held) := by
          refine (split.append_left _).trans ?_
          simp only [← List.append_assoc]
          refine List.Perm.append_right _ ?_
          refine List.perm_append_comm.trans ?_
          simp
        refine ⟨fun l' o' a' => ?_, fun l' m => ?_, fun l' o' a' => ?_⟩
        · rw [Heap.at_put _ _ lt] at a'
          by_cases c : l' = l
          · simp [c] at a'
          · simp [c] at a'
            have := g.count l' o' a'
            have ne : ¬ l = l' := fun e => c e.symm
            rw [← p.count_eq]
            simpa [List.count_cons, ne] using this
        · have m' := p.mem_iff.2 m
          have c : l' ≠ l := fun e => al (e ▸ m')
          obtain ⟨o', a'⟩ := g.alive l' (List.mem_cons_of_mem _ m')
          exact ⟨o', by simp [Heap.at_put _ _ lt, c, a']⟩
        · rw [Heap.at_put _ _ lt] at a'
          by_cases c : l' = l
          · simp [c] at a'
          · simp [c] at a'
            obtain ⟨t, r⟩ := g.tree l' o' a'
            refine ⟨t, (Keeps.put (R := [.ref l']) lt fun r => ?_).rep r (.root (by simp))⟩
            have := r.mem
            simp at this
            rcases this with e | m
            · exact c e.symm
            · exact al (List.mem_append_right _ m)
      obtain ⟨H', e, g', k'⟩ := release_ok (n := n) g1 (by
        have := split.length_eq
        simp at le this ⊢; omega)
      exact ⟨H', by simp [Counted.release, a, one, e], g',
        (k0.mono fun w m => by simp [m]).trans k'⟩
    · have c := g.count l o a
      have g1 : Good (H.put l (some { o with count := o.count - 1 })) (ws ++ R) := by
        refine g.recount a _ ?_ (by omega) fun l' n => ?_
        · have := c.1; simp at this ⊢; omega
        · have : ¬ l = l' := fun e => n e.symm
          simp [this]
      have len : (H.put l (some { o with count := o.count - 1 })).held.length = H.held.length :=
        ((Heap.held_put { o with count := o.count - 1 } lt).trans (Heap.held_split a).symm).length_eq
      obtain ⟨H', e, g', k'⟩ := release_ok (n := n) g1 (by simp at le ⊢; omega)
      exact ⟨H', by simp [Counted.release, a, one, e], g', (Keeps.recount a _).trans k'⟩

theorem dec_ok {H R w} (g : Good H (w :: R)) :
    ∃ H', Counted.dec H w = some H' ∧ Good H' R ∧ Keeps R H H' :=
  release_ok (ws := [w]) g (by simp)

/-- A new object takes over what it holds. -/
theorem new_ok {H R ws} (tag : Nat) (g : Good H (ws ++ R)) :
    Good (H ++ [some ⟨1, tag, ws⟩]) (.ref H.length :: R) := by
  have fresh : .ref H.length ∉ (ws ++ R) ++ H.held := fun m => by
    obtain ⟨o, a⟩ := g.alive _ m
    simp [Heap.at_length] at a
  have held : Heap.held (H ++ [some ⟨1, tag, ws⟩]) = H.held ++ ws := by simp [Heap.held]
  have p : (R ++ (H.held ++ ws)).Perm ((ws ++ R) ++ H.held) := by
    refine List.perm_iff_count.2 fun w => ?_
    simp only [List.count_append]; omega
  refine ⟨fun l o a => ?_, fun l m => ?_, fun l o a => ?_⟩
  · rw [held, List.cons_append, List.count_cons, p.count_eq]
    rcases Heap.at_new_inv a with a | ⟨rfl, e⟩
    · have : ¬ H.length = l := by have := Heap.at_lt a; omega
      simpa [this] using g.count l o a
    · cases e
      simp only [List.count_eq_zero.2 fresh]
      simp
  · rw [held, List.cons_append] at m
    rcases List.mem_cons.1 m with e | m
    · cases e; exact ⟨_, Heap.at_new _ _⟩
    · obtain ⟨o, a⟩ := g.alive l (p.mem_iff.1 m)
      exact ⟨o, Heap.at_new_old _ a⟩
  · have old : ∀ w, w ∈ (ws ++ R) ++ H.held → ∃ t, Rep (H ++ [some ⟨1, tag, ws⟩]) t w := by
      intro w m
      obtain ⟨t, r⟩ := g.has_tree m
      exact ⟨t, (Keeps.new (R := [w]) _).rep r (.root (by simp))⟩
    rcases Heap.at_new_inv a with a | ⟨rfl, e⟩
    · obtain ⟨t, r⟩ := g.tree l o a
      exact ⟨t, (Keeps.new (R := [.ref l]) _).rep r (.root (by simp))⟩
    · cases e
      obtain ⟨ts, len, all⟩ := All2.choose (P := fun w t => Rep (H ++ [some ⟨1, tag, ws⟩]) t w)
        (xs := ws) fun w m => old w (by simp [m])
      exact ⟨_, Rep.node (Heap.at_new _ _) len.symm fun i t w e e' => all i w t e' e⟩

/-- An object that nothing else holds is changed in place: it gives back
`out` and takes over `add`. -/
theorem change_ok {H R l o fs add out} (g : Good H (.ref l :: (add ++ R))) (a : H.at l = some o)
    (one : o.count = 1) (p : (fs ++ out).Perm (o.fields ++ add)) :
    Good (H.put l (some { o with fields := fs })) (.ref l :: (out ++ R)) ∧
    ∀ Q, (∀ w ∈ Q, w ∈ add ++ R ++ H.held) → Keeps Q H (H.put l (some { o with fields := fs })) := by
  have lt := Heap.at_lt a
  have al := Good.alone g a one
  have keeps : ∀ Q, (∀ w ∈ Q, w ∈ add ++ R ++ H.held) →
      Keeps Q H (H.put l (some { o with fields := fs })) := by
    intro Q q
    refine Keeps.put lt fun r => al ?_
    rcases List.mem_append.1 r.mem with m | m
    · exact q _ m
    · exact List.mem_append_right _ m
  have ph := Heap.held_put { o with fields := fs } lt
  have split := Heap.held_split a
  have total : ∀ w, ((out ++ R) ++ (H.put l (some { o with fields := fs })).held).count w =
      ((add ++ R) ++ H.held).count w := by
    intro w
    have h1 := ph.count_eq w
    have h2 := split.count_eq w
    have h3 := p.count_eq w
    simp only [List.count_append] at *
    omega
  have mem : ∀ w, w ∈ (out ++ R) ++ (H.put l (some { o with fields := fs })).held →
      w ∈ (add ++ R) ++ H.held := fun w m =>
    List.count_pos_iff.1 (by rw [← total]; exact List.count_pos_iff.2 m)
  have old : ∀ w, w ∈ (add ++ R) ++ H.held →
      ∃ t, Rep (H.put l (some { o with fields := fs })) t w := by
    intro w m
    obtain ⟨t, r⟩ := g.has_tree (List.mem_cons_of_mem _ m)
    exact ⟨t, (keeps [w] (by simpa using m)).rep r (.root (by simp))⟩
  refine ⟨⟨fun l' o' a' => ?_, fun l' m => ?_, fun l' o' a' => ?_⟩, keeps⟩
  · rw [List.cons_append, List.count_cons, total, ← List.count_cons]
    rw [Heap.at_put _ _ lt] at a'
    by_cases c : l' = l
    · subst c; simp at a'; subst a'; exact g.count l' o a
    · simp [c] at a'; exact g.count l' o' a'
  · rw [Heap.at_put _ _ lt]
    by_cases c : l' = l
    · simp [c]
    · simp only [c, ite_false]
      rcases List.mem_cons.1 m with e | m
      · cases e; exact absurd rfl c
      · exact g.alive l' (List.mem_cons_of_mem _ (mem _ m))
  · rw [Heap.at_put _ _ lt] at a'
    by_cases c : l' = l
    · subst c; simp at a'; subst a'
      obtain ⟨ts, len, all⟩ := All2.choose
        (P := fun w t => Rep (H.put l' (some { o with fields := fs })) t w) (xs := fs)
        fun w m => old w (mem w (List.mem_append_right _
          (Heap.mem_held (l := l') (o := { o with fields := fs })
            (by simp [Heap.at_put _ _ lt]) m)))
      exact ⟨_, Rep.node (o := { o with fields := fs }) (by simp [Heap.at_put _ _ lt]) len.symm
        fun i t w e e' => all i w t e' e⟩
    · simp [c] at a'
      by_cases m : .ref l' ∈ (add ++ R) ++ H.held
      · exact old _ m
      · have := g.count l' o' a'
        have ne : ¬ l = l' := fun e => c e.symm
        have h0 := List.count_eq_zero.2 m
        rw [List.cons_append, List.count_cons, h0] at this
        simp [ne] at this
        omega

/-- `unshare` gives an object that nothing else holds, with the same tag and
the same fields. -/
theorem unshare_ok {H R l o} (g : Good H (.ref l :: R)) (a : H.at l = some o) :
    ∃ l' H', Counted.unshare H l = some (l', H') ∧ H'.at l' = some { o with count := 1 } ∧
      Good H' (.ref l' :: R) ∧ Keeps (o.fields ++ R) H H' := by
  by_cases one : o.count = 1
  · refine ⟨l, H, by simp [Counted.unshare, a, one], ?_, g, Keeps.refl _ _⟩
    rw [a]; cases o; simp at one; simp [one]
  · obtain ⟨H1, e1, g1, k1⟩ := incAll_ok g fun w m => Heap.mem_held a m
    obtain ⟨H2, e2, g2, k2⟩ := dec_ok (g1.perm List.perm_middle)
    refine ⟨H2.length, H2 ++ [some { o with count := 1 }], ?_, Heap.at_new _ _, new_ok _ g2,
      ((k1 _).trans k2).trans (Keeps.new _)⟩
    simp [Counted.unshare, a, one, e1, e2]

end HexCore.Counts
