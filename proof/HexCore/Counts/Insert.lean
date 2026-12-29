import HexCore.Counts.Sound

/-!
# Putting the counts in

A program is written without `inc` and `dec`. `insert` puts them where
`crates/hex-codegen/src/rc.rs` says: a variable owns one reference while a
later step may still use it, and that reference is given up right after the
last use.

- A step that takes over a variable which stays live, which it also reads,
  which it takes over once more, or which is borrowed, gets an `inc` first.
- A variable a step reads for the last time gets a `dec` after that step.
- A variable that is never used gets a `dec` where it is defined.
- A branch, and a function, starts with a `dec` of what it does not use.

The result is balanced, whichever parameters are said to be owned, so
`counting_is_right` holds of it.
-/

namespace HexCore.Counts

/-- What a step uses. -/
def Rhs.uses (S : Sigs) (r : Rhs) : List Name := r.takes S ++ r.lends S

/-- What a block uses, and the names it sets itself. -/
def Code.uses (S : Sigs) : Code → List Name
  | .ret x => [x]
  | .inc x k | .dec x k => x :: k.uses S
  | .set _ r k => r.uses S ++ k.uses S
  | .test x _ a b => x :: (a.uses S ++ b.uses S)
  | .block _ c k => c.uses S ++ k.uses S

def incs : List Name → Code → Code
  | [], k => k
  | x :: xs, k => .inc x (incs xs k)

def decs : List Name → Code → Code
  | [], k => k
  | x :: xs, k => .dec x (decs xs k)

/-- `ys` without the last place of each of `moved`: what needs an `inc`
before `ys` are taken over, when `moved` are handed over. -/
def extra (moved : List Name) : List Name → List Name
  | [] => []
  | y :: ys => if y ∈ moved ∧ y ∉ ys then extra moved ys else y :: extra moved ys

/-- `O` own a reference when the block starts. -/
def insert (S : Sigs) : Code → List Name → Code
  | c, O =>
    let live := O.filter (· ∈ c.uses S)
    decs (O.filter (· ∉ c.uses S)) <|
    match c with
    | .ret x => if x ∈ live then .ret x else .inc x (.ret x)
    | .inc x k => .inc x (insert S k live)
    | .dec x k => .dec x (insert S k live)
    | .set x r k =>
      if r.isPeek then .set x r (insert S k live)
      else
        let kept := fun y => y ∈ k.uses S ∨ y ∈ r.lends S ∨ y ∉ r.takes S
        incs (extra (live.filter fun y => ¬ kept y) (r.takes S)) <|
          .set x r (insert S k (x :: live.filter fun y => kept y))
    | .test x t a b => .test x t (insert S a live) (insert S b live)
    | .block x c k =>
      .block x (insert S c (live.filter (· ∉ k.uses S)))
        (insert S k (x :: live.filter (· ∈ k.uses S)))

def Prog.insert (P : Prog) : Prog :=
  P.map fun g => { g with body := Counts.insert (sigs P) g.body (g.params true) }

/-- A block without counts that uses only names in scope, and sets only new
ones. `B` are those that are borrowed. -/
inductive Scoped (S : Sigs) : List Name → List Name → Code → Prop where
  | ret {B V x} : x ∈ B ++ V → Scoped S B V (.ret x)
  | set {B V x r k} : r.isPeek = false → r.fits S → (∀ y ∈ r.uses S, y ∈ B ++ V) →
      x ∉ B ++ V → Scoped S B (x :: V) k → Scoped S B V (.set x r k)
  | peek {B V x y i k} : y ∈ B → i ∈ B ++ V → x ∉ B ++ V → Scoped S (x :: B) V k →
      Scoped S B V (.set x (.peek y i) k)
  | test {B V x t a b} : x ∈ B ++ V → Scoped S B V a → Scoped S B V b →
      Scoped S B V (.test x t a b)
  | block {B V x c k} : Scoped S B V c → x ∉ B ++ V → Scoped S B (x :: V) k →
      Scoped S B V (.block x c k)

def Prog.Scoped (P : Prog) : Prop :=
  ∀ g ∈ P, HexCore.Counts.Scoped (sigs P) (g.params false) (g.params true) g.body

/-! ## The result is balanced -/

theorem Balanced.perm {S B O O' c} (b : Balanced S B O c) (p : O.Perm O') : Balanced S B O' c := by
  induction b generalizing O' with
  | ret => rw [List.perm_singleton.1 p.symm]; exact .ret
  | inc m _ ih => exact .inc ((p.append_left _).mem_iff.1 m) (ih (p.cons _))
  | dec q b _ => exact .dec (p.symm.trans q) b
  | set np f q l n b _ => exact .set np f (p.symm.trans q) l n b
  | peek my mi n _ ih =>
    exact .peek my ((p.append_left _).mem_iff.1 mi)
      (fun m => n ((p.append_left _).mem_iff.2 m)) (ih p)
  | test m _ _ iha ihb => exact .test ((p.append_left _).mem_iff.1 m) (iha p) (ihb p)
  | block q c n k _ _ => exact .block (p.symm.trans q) c n k

theorem Balanced.decs {S B O k} (b : Balanced S B O k) :
    ∀ xs, Balanced S B (xs ++ O) (Counts.decs xs k)
  | [] => b
  | _ :: xs => .dec (.refl _) (b.decs xs)

theorem Balanced.incs {S B k} : ∀ {xs O}, Balanced S B (xs ++ O) k → (∀ x ∈ xs, x ∈ B ++ O) →
    Balanced S B O (Counts.incs xs k)
  | [], _, b, _ => b
  | x :: xs, O, b, m => by
    refine .inc (m x (by simp)) (Balanced.incs (b.perm List.perm_middle.symm) fun y my => ?_)
    have := m y (by simp [my])
    simp only [List.mem_append, List.mem_cons] at this ⊢
    exact this.imp id .inr

theorem parts {O : List Name} (p : Name → Prop) [DecidablePred p] :
    (O.filter (fun y => ¬ p y) ++ O.filter (fun y => p y)).Perm O := by
  have h := List.filter_append_perm (fun y => decide (p y)) O
  refine List.perm_append_comm.trans ?_
  simpa using h

/-- Dropping what a block does not use, first. -/
theorem Balanced.drop {S B O k} (p : Name → Prop) [DecidablePred p]
    (b : Balanced S B (O.filter fun y => p y) k) :
    Balanced S B O (Counts.decs (O.filter fun y => ¬ p y) k) :=
  (b.decs _).perm (parts p)

theorem extra_count (moved : List Name) (a : Name) : ∀ ys : List Name,
    (extra moved ys).count a + (if a ∈ moved ∧ a ∈ ys then 1 else 0) = ys.count a
  | [] => by simp [extra]
  | y :: ys => by
    have ih := extra_count moved a ys
    simp only [extra]
    by_cases e : y = a
    · subst e
      by_cases m : y ∈ moved <;> by_cases n : y ∈ ys <;>
        simp only [m, n, List.count_cons, List.mem_cons] at ih ⊢ <;> simp at ih ⊢ <;> omega
    · have e' : ¬ a = y := fun h => e h.symm
      split <;> simp only [List.count_cons, List.mem_cons, e', false_or] <;> simp [e] <;> omega

theorem extra_perm {moved ys : List Name} (n : moved.Nodup) (s : ∀ y ∈ moved, y ∈ ys) :
    (extra moved ys ++ moved).Perm ys := by
  refine List.perm_iff_count.2 fun a => ?_
  rw [List.count_append, ← extra_count moved a ys, n.count]
  by_cases m : a ∈ moved
  · simp [m, s a m]
  · simp [m]

theorem extra_mem {moved : List Name} {y} : ∀ {ys : List Name}, y ∈ extra moved ys → y ∈ ys
  | [], h => by simp [extra] at h
  | z :: ys, h => by
    simp only [extra] at h
    split at h
    · exact List.mem_cons_of_mem _ (extra_mem h)
    · rcases List.mem_cons.1 h with e | h
      · simp [e]
      · exact List.mem_cons_of_mem _ (extra_mem h)

theorem insert_balanced {S B V c} (s : Scoped S B V c) : ∀ {B' O}, (∀ y ∈ B, y ∈ B') →
    (∀ y ∈ B', y ∈ B ++ V) → O.Nodup → (∀ y ∈ O, y ∈ V) →
    (∀ y ∈ c.uses S, y ∈ B ++ V → y ∈ B' ++ O) → Balanced S B' O (insert S c O) := by
  induction s with
  | @ret B V x m =>
    intro B' O b1 b2 nd o1 u
    unfold insert
    refine Balanced.drop (· ∈ (Code.ret x).uses S) ?_
    have mx := u x (by simp [Code.uses]) m
    by_cases c : x ∈ O
    · have e : (O.filter fun y => y ∈ (Code.ret x).uses S) = [x] := by
        refine List.perm_singleton.1 ((List.perm_ext_iff_of_nodup (nd.filter _) (by simp)).2 ?_)
        intro y; simp only [Code.uses, List.mem_filter, List.mem_singleton]
        constructor
        · intro h; simpa using h.2
        · intro h; subst h; simp [c]
      simp only [e, List.mem_singleton, ite_true]
      exact .ret
    · have e : (O.filter fun y => y ∈ (Code.ret x).uses S) = [] := by
        rw [List.filter_eq_nil_iff]
        intro y my h
        simp [Code.uses] at h; subst h; exact c my
      simp only [e, List.not_mem_nil, ite_false]
      exact .inc (by simpa [c] using mx) .ret
  | @set B V x r k np fits uses fresh _ ih =>
    intro B' O b1 b2 nd o1 u
    unfold insert
    refine Balanced.drop (· ∈ (Code.set x r k).uses S) ?_
    simp only [np, Bool.false_eq_true, ite_false]
    generalize hl : (O.filter fun y => y ∈ (Code.set x r k).uses S) = live
    have ndl : live.Nodup := hl ▸ nd.filter _
    have inV : ∀ y ∈ live, y ∈ V := fun y m => by
      rw [← hl] at m; exact o1 y (List.mem_filter.1 m).1
    have there : ∀ y ∈ (Code.set x r k).uses S, y ∈ B ++ V → y ∈ B' ++ live := fun y m s => by
      have := u y m s
      simp only [List.mem_append] at this ⊢
      exact this.imp id fun h => by rw [← hl]; simp [h, m]
    let kept : Name → Prop := fun y => y ∈ k.uses S ∨ y ∈ r.lends S ∨ y ∉ r.takes S
    have moved : ∀ y ∈ live.filter (fun y => ¬ kept y), y ∈ r.takes S := fun y m => by
      have := (List.mem_filter.1 m).2
      simp only [kept, decide_eq_true_eq, not_or, Decidable.not_not] at this
      exact this.2.2
    have p1 := extra_perm (ndl.filter fun y => ¬ kept y) moved
    have p2 := parts (O := live) kept
    have keep : ∀ y ∈ B' ++ live, kept y → y ∈ B' ++ live.filter (fun y => kept y) :=
      fun y m h => by
        simp only [List.mem_append] at m ⊢
        exact m.imp id fun m => by simp only [List.mem_filter]; exact ⟨m, by simpa using h⟩
    have scope : ∀ y ∈ B' ++ live, y ∈ B ++ V := fun y m => by
      rcases List.mem_append.1 m with m | m
      · exact b2 y m
      · exact List.mem_append_right _ (inV y m)
    refine Balanced.incs (O := live) (.set (O' := live.filter fun y => kept y) np fits ?_ ?_ ?_ ?_) ?_
    · refine ((p2.symm.append_left _).trans ?_)
      rw [← List.append_assoc]
      exact p1.append_right _
    · intro y m
      exact keep y (there y (by simp [Code.uses, Rhs.uses, m]) (uses y (by simp [Rhs.uses, m])))
        (.inr (.inl m))
    · intro m
      refine fresh (scope x ?_)
      simp only [List.mem_append, List.mem_filter] at m ⊢
      exact m.imp id And.left
    · refine ih b1 (fun y m => ?_) ?_ (fun y m => ?_) fun y m s => ?_
      · have := b2 y m
        simp only [List.mem_append, List.mem_cons] at this ⊢
        exact this.imp id .inr
      · refine List.nodup_cons.2 ⟨fun m => fresh ?_, ndl.filter _⟩
        exact List.mem_append_right _ (inV x (List.mem_filter.1 m).1)
      · rcases List.mem_cons.1 m with e | m
        · simp [e]
        · exact List.mem_cons_of_mem _ (inV y (List.mem_filter.1 m).1)
      · by_cases e : y = x
        · simp [e]
        · have s : y ∈ B ++ V := by simpa [e] using s
          have := keep y (there y (by simp [Code.uses, m]) s) (.inl m)
          simp only [List.mem_append, List.mem_cons] at this ⊢
          exact this.imp id .inr
    · intro y m
      have m := extra_mem m
      exact there y (by simp [Code.uses, Rhs.uses, m]) (uses y (by simp [Rhs.uses, m]))
  | @peek B V x y i k my mi fresh _ ih =>
    intro B' O b1 b2 nd o1 u
    unfold insert
    refine Balanced.drop (· ∈ (Code.set x (.peek y i) k).uses S) ?_
    simp only [Rhs.isPeek, ite_true]
    have there : ∀ z ∈ (Code.set x (.peek y i) k).uses S, z ∈ B ++ V →
        z ∈ B' ++ O.filter (fun z => z ∈ (Code.set x (.peek y i) k).uses S) := fun z m s => by
      have := u z m s
      simp only [List.mem_append, List.mem_filter] at this ⊢
      exact this.imp id fun h => ⟨h, by simpa using m⟩
    refine .peek (b1 y my) (there i (by simp [Code.uses, Rhs.uses, Rhs.lends]) mi) ?_ ?_
    · intro m
      refine fresh ?_
      rcases List.mem_append.1 m with m | m
      · exact b2 x m
      · exact List.mem_append_right _ (o1 x (List.mem_filter.1 m).1)
    · refine ih (fun z m => ?_) (fun z m => ?_) (nd.filter _)
        (fun z m => o1 z (List.mem_filter.1 m).1) fun z m s => ?_
      · rcases List.mem_cons.1 m with e | m
        · simp [e]
        · exact List.mem_cons_of_mem _ (b1 z m)
      · rcases List.mem_cons.1 m with e | m
        · simp [e]
        · simpa using .inr (by simpa using b2 z m)
      · by_cases e : z = x
        · simp [e]
        · have s : z ∈ B ++ V := by simpa [e] using s
          exact List.mem_cons_of_mem _ (there z (by simp [Code.uses, m]) s)
  | @test B V x t a b m _ _ iha ihb =>
    intro B' O b1 b2 nd o1 u
    unfold insert
    refine Balanced.drop (· ∈ (Code.test x t a b).uses S) ?_
    have there : ∀ z ∈ (Code.test x t a b).uses S, z ∈ B ++ V →
        z ∈ B' ++ O.filter (fun z => z ∈ (Code.test x t a b).uses S) := fun z m s => by
      have := u z m s
      simp only [List.mem_append, List.mem_filter] at this ⊢
      exact this.imp id fun h => ⟨h, by simpa using m⟩
    exact .test (there x (by simp [Code.uses]) m)
      (iha b1 b2 (nd.filter _) (fun z m => o1 z (List.mem_filter.1 m).1) fun z m s =>
        there z (by simp [Code.uses, m]) s)
      (ihb b1 b2 (nd.filter _) (fun z m => o1 z (List.mem_filter.1 m).1) fun z m s =>
        there z (by simp [Code.uses, m]) s)
  | @block B V x c k _ fresh _ ihc ihk =>
    intro B' O b1 b2 nd o1 u
    unfold insert
    refine Balanced.drop (· ∈ (Code.block x c k).uses S) ?_
    generalize hl : (O.filter fun y => y ∈ (Code.block x c k).uses S) = live
    have ndl : live.Nodup := hl ▸ nd.filter _
    have inV : ∀ y ∈ live, y ∈ V := fun y m => by
      rw [← hl] at m; exact o1 y (List.mem_filter.1 m).1
    have there : ∀ y ∈ (Code.block x c k).uses S, y ∈ B ++ V → y ∈ B' ++ live := fun y m s => by
      have := u y m s
      simp only [List.mem_append] at this ⊢
      exact this.imp id fun h => by rw [← hl]; simp [h, m]
    refine .block (parts (O := live) (· ∈ k.uses S)).symm ?_ ?_ ?_
    · refine ihc (fun y m => List.mem_append_right _ (b1 y m)) (fun y m => ?_) (ndl.filter _)
        (fun y m => inV y (List.mem_filter.1 m).1) fun y m s => ?_
      · rcases List.mem_append.1 m with m | m
        · exact List.mem_append_right _ (inV y (List.mem_filter.1 m).1)
        · exact b2 y m
      · have := there y (by simp [Code.uses, m]) s
        by_cases h : y ∈ k.uses S <;> simp_all
        exact Or.comm.1 this
    · intro m
      refine fresh ?_
      rcases List.mem_append.1 m with m | m
      · exact b2 x m
      · exact List.mem_append_right _ (inV x (List.mem_filter.1 m).1)
    · refine ihk b1 (fun y m => ?_) ?_ (fun y m => ?_) fun y m s => ?_
      · have := b2 y m
        simp only [List.mem_append, List.mem_cons] at this ⊢
        exact this.imp id .inr
      · refine List.nodup_cons.2 ⟨fun m => fresh ?_, ndl.filter _⟩
        exact List.mem_append_right _ (inV x (List.mem_filter.1 m).1)
      · rcases List.mem_cons.1 m with e | m
        · simp [e]
        · exact List.mem_cons_of_mem _ (inV y (List.mem_filter.1 m).1)
      · by_cases e : y = x
        · simp [e]
        · have s : y ∈ B ++ V := by simpa [e] using s
          have := there y (by simp [Code.uses, m]) s
          simp only [List.mem_append, List.mem_cons, List.mem_filter] at this ⊢
          exact this.imp id fun h => .inr ⟨h, by simpa using m⟩

/-! ## The meaning is the same -/

theorem code_decs (call : Nat → List Tree → Res Tree) (env k) :
    ∀ xs, Copies.code call (decs xs k) env = Copies.code call k env
  | [] => rfl
  | _ :: xs => by simp only [decs, Copies.code, code_decs call env k xs]

theorem code_incs (call : Nat → List Tree → Res Tree) (env k) :
    ∀ xs, Copies.code call (incs xs k) env = Copies.code call k env
  | [] => rfl
  | _ :: xs => by simp only [incs, Copies.code, code_incs call env k xs]

theorem code_insert (S : Sigs) (call : Nat → List Tree → Res Tree) (c : Code) :
    ∀ O env, Copies.code call (insert S c O) env = Copies.code call c env := by
  induction c with
  | ret x => intro O env; unfold insert; rw [code_decs]; dsimp only; split <;> rfl
  | inc x k ih | dec x k ih =>
    intro O env; unfold insert; rw [code_decs]; simp only [Copies.code, ih]
  | set x r k ih =>
    intro O env; unfold insert; rw [code_decs]; dsimp only; split
    · simp only [Copies.code, ih]
    · rw [code_incs]; simp only [Copies.code, ih]
  | test x t a b iha ihb =>
    intro O env; unfold insert; rw [code_decs]; simp only [Copies.code, iha, ihb]
  | block x c k ihc ihk =>
    intro O env; unfold insert; rw [code_decs]; simp only [Copies.code, ihc, ihk]

theorem call_insert (P : Prog) : ∀ n, Copies.call P.insert n = Copies.call P n
  | 0 => rfl
  | n + 1 => by
    funext f vs
    have ih := call_insert P n
    simp only [Prog.insert] at ih
    simp only [Copies.call, Prog.insert, List.getElem?_map, ih]
    cases P[f]? with
    | none => rfl
    | some g => simp only [Option.map_some, code_insert]

theorem sigs_insert (P : Prog) : sigs P.insert = sigs P := by
  funext f
  simp only [sigs, Prog.insert, List.getElem?_map, Option.map_map]
  rfl

theorem pick_sublist {α} (m : Bool) : ∀ (bs : List Bool) (xs : List α), (pick m bs xs).Sublist xs
  | [], xs => by simp [pick]
  | _ :: _, [] => by simp [pick]
  | b :: bs, x :: xs => by
    simp only [pick]; split
    · exact (pick_sublist m bs xs).cons_cons x
    · exact (pick_sublist m bs xs).cons x

theorem Prog.Scoped.balanced {P : Prog} (s : P.Scoped) : P.insert.Balanced := by
  intro g m
  rw [sigs_insert]
  obtain ⟨g', m', rfl⟩ := List.mem_map.1 m
  exact insert_balanced (s g' m') (fun _ m => m) (fun _ m => List.mem_append_left _ m)
    ((pick_sublist _ _ _).nodup List.nodup_range) (fun _ m => m) fun _ _ m => m

/-- **A program with the counts put in** does on the heap what it means: the
same result, the same panic, and never an object that was freed; and once its
result is given back, no object is left. It does not matter which parameters
are said to be owned. -/
theorem inserted_counts_are_right {P : Prog} (s : P.Scoped) {n f : Nat} :
    match Copies.call P n f [] with
    | .ok t => ∃ w H, Counted.call P.insert n f [] [] = .ok (w, H) ∧ Rep H t w ∧
        ∃ H', Counted.dec H w = some H' ∧ ∀ l, H'.at l = none
    | .panic => Counted.call P.insert n f [] [] = .panic
    | .timeout => Counted.call P.insert n f [] [] = .timeout
    | .wrong => True := by
  have h := counting_is_right s.balanced (n := n) (f := f)
  rwa [call_insert] at h

end HexCore.Counts
