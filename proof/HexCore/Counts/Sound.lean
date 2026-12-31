import HexCore.Counts.Invariant
import HexCore.Counts.Rules

/-!
# A balanced program is right

On the heap it computes what it would with copies, never uses an object that
was freed, and at the end holds nothing but its result.
-/

namespace HexCore.Counts

/-- The two meanings agree, and `R`, which others own, is left alone. -/
def Agrees (R : List Word) (H : Heap) : Res Tree → Res (Word × Heap) → Prop
  | .ok t, .ok (w, H') => Good H' (w :: R) ∧ Rep H' t w ∧ Keeps R H H'
  | .panic, .panic => True
  | .timeout, .timeout => True
  | .wrong, _ => True
  | _, _ => False

theorem Agrees.after {R H H' a b} (h : Agrees R H' a b) (k : Keeps R H H') : Agrees R H a b := by
  cases a <;> cases b <;> simp_all [Agrees]
  exact k.trans h.2.2

theorem Agrees.bind {R R' H a b f g} (h : Agrees R' H a b) (sub : ∀ w ∈ R, w ∈ R')
    (next : ∀ t w H', Good H' (w :: R') → Rep H' t w → Keeps R' H H' →
      Agrees R H' (f t) (g (w, H'))) : Agrees R H (a.bind f) (b.bind g) := by
  cases a with
  | wrong => simp [Res.bind, Agrees]
  | panic => cases b <;> simp_all [Res.bind, Agrees]
  | timeout => cases b <;> simp_all [Res.bind, Agrees]
  | ok t =>
    cases b with
    | ok p =>
      obtain ⟨w, H'⟩ := p
      obtain ⟨g1, r1, k1⟩ := h
      exact (next t w H' g1 r1 k1).after (k1.mono sub)
    | _ => simp [Agrees] at h

/-- What the proof asks of a call. -/
def CallsOk (S : Sigs) (tc : Nat → List Tree → Res Tree)
    (wc : Nat → List Word → Heap → Res (Word × Heap)) : Prop :=
  ∀ f ts ws H R, (∀ bs, S f = some bs → Good H (pick true bs ws ++ R) ∧
      ∀ w ∈ pick false bs ws, Reach H R w) →
    All2 (Rep H) ts ws → Agrees R H (tc f ts) (wc f ws H)

theorem _root_.HexCore.All2.of_map {α β γ} {P : α → β → Prop} {f : γ → α} {g : γ → β} :
    ∀ {ys : List γ}, (∀ y ∈ ys, P (f y) (g y)) → All2 P (ys.map f) (ys.map g)
  | [], _ => All2.nil
  | y :: ys, h => All2.cons (h y (by simp)) (All2.of_map fun z m => h z (by simp [m]))

theorem _root_.HexCore.All2.set_both {α β} {P : α → β → Prop} {xs ys x y} {i : Nat} (h : All2 P xs ys)
    (p : P x y) : All2 P (xs.set i x) (ys.set i y) := by
  refine ⟨by simp [h.1], fun j a b ea eb => ?_⟩
  rw [List.getElem?_set] at ea eb
  by_cases c : i = j
  · simp only [c, ite_true] at ea eb
    split at ea <;> split at eb <;> simp_all
  · simp only [c, ite_false] at ea eb
    exact h.2 j a b ea eb

theorem Rep.of_all {H l o ts} (a : H.at l = some o) (h : All2 (Rep H) ts o.fields) :
    Rep H (.node o.tag ts) (.ref l) := .node a h.1 fun i t w e e' => h.2 i t w e e'

theorem Rep.node_inv {H tag ts w} (h : Rep H (.node tag ts) w) :
    ∃ l o, w = .ref l ∧ H.at l = some o ∧ o.tag = tag ∧ All2 (Rep H) ts o.fields := by
  cases h with
  | node a len all => exact ⟨_, _, rfl, a, rfl, len, fun i t w e e' => all i t w e e'⟩

theorem Rep.int_inv {H n w} (h : Rep H (.int n) w) : w = .int n := by cases h; rfl

theorem nth_some {α} {xs : List α} {n : Int} {x} (h : nth xs n = some x) :
    xs[n.toNat]? = some x := by unfold nth at h; split at h <;> simp_all

/-- The two lists have an element there, or neither has. -/
theorem nth_both {H ts ws} (h : All2 (Rep H) ts ws) (n : Int) :
    (nth ts n = none ∧ nth ws n = none) ∨
    ∃ t w, nth ts n = some t ∧ nth ws n = some w ∧ Rep H t w := by
  unfold nth
  by_cases c : n < 0
  · simp [c]
  · simp only [c, ite_false]
    cases e : ts[n.toNat]? with
    | none =>
      left; refine ⟨rfl, ?_⟩
      rw [List.getElem?_eq_none_iff] at *
      have := h.1; omega
    | some t =>
      obtain ⟨w, e', r⟩ := h.get_left e
      exact .inr ⟨t, w, rfl, e', r⟩

theorem perm_set {α} : ∀ {xs : List α} {i : Nat} {x} (y : α), xs[i]? = some x →
    (xs.set i y ++ [x]).Perm (xs ++ [y])
  | [], _, _, _, h => by simp at h
  | a :: xs, 0, x, y, h => by
    simp at h; subst h
    simp only [List.set_cons_zero]
    exact (List.perm_append_comm (l₁ := y :: xs) (l₂ := [a])).trans
      (.cons a (List.perm_append_comm (l₁ := [y]) (l₂ := xs)))
  | a :: xs, i + 1, x, y, h => .cons a (perm_set (xs := xs) y (by simpa using h))

section
variable {S : Sigs} {tc : Nat → List Tree → Res Tree}
  {wc : Nat → List Word → Heap → Res (Word × Heap)}
  {te : Name → Tree} {env : Name → Word}

/-- Changing an object: the part `set` and `push` share. -/
theorem unshare_rep {H R l o z tz ts} (g : Good H (.ref l :: z :: R)) (a : H.at l = some o)
    (all : All2 (Rep H) ts o.fields) (rz : Rep H tz z) :
    ∃ l' H', Counted.unshare H l = some (l', H') ∧ H'.at l' = some { o with count := 1 } ∧
      Good H' (.ref l' :: z :: R) ∧ Keeps R H H' ∧
      All2 (Rep H') ts o.fields ∧ Rep H' tz z := by
  obtain ⟨l', H', e, a', g', k⟩ := unshare_ok g a
  refine ⟨l', H', e, a', g', k.mono fun w m => by simp [m], ?_, k.rep rz (.root (by simp))⟩
  exact ⟨all.1, fun i t w e e' => k.rep (all.2 i t w e e')
    (.root (List.mem_append_left _ (List.mem_of_getElem? e')))⟩

theorem rhs_ok (calls : CallsOk S tc wc) {H R r}
    (np : r.isPeek = false) (fits : r.fits S) (g : Good H ((r.takes S).map env ++ R))
    (lent : ∀ y ∈ r.lends S, Reach H R (env y))
    (rep : ∀ y ∈ r.takes S ++ r.lends S, Rep H (te y) (env y)) :
    Agrees R H (Copies.rhs tc te r) (Counted.rhs wc env H r) := by
  cases r with
  | int n => exact ⟨Good.int.2 g, .int n, .refl _ _⟩
  | add y z =>
    have ry := rep y (by simp [Rhs.lends])
    have rz := rep z (by simp [Rhs.lends])
    simp only [Copies.rhs, Counted.rhs]
    cases ey : te y <;> cases ez : te z <;> simp only [Agrees]
    rw [ey] at ry; rw [ez] at rz
    rw [ry.int_inv, rz.int_inv]
    exact ⟨Good.int.2 g, .int _, .refl _ _⟩
  | peek y i => simp [Rhs.isPeek] at np
  | get y i =>
    have ry := rep y (by simp [Rhs.lends])
    have ri := rep i (by simp [Rhs.lends])
    simp only [Copies.rhs, Counted.rhs]
    cases ey : te y <;> cases ei : te i <;> simp only [Agrees]
    rename_i tag ts n
    rw [ey] at ry; rw [ei] at ri
    obtain ⟨l, o, el, a, _, all⟩ := ry.node_inv
    rw [ri.int_inv, el]
    simp only [a]
    rcases nth_both all n with ⟨e, e'⟩ | ⟨t, w, e, e', r⟩
    · simp [e, e', Res.of]
    · obtain ⟨H', e1, g1, k1⟩ := inc_ok g
        (List.mem_append_right _ (Heap.mem_held a (List.mem_of_getElem? (nth_some e'))))
      simp only [e, e', e1, Res.of, Option.map_some]
      exact ⟨g1, (k1 [w]).rep r (.root (by simp)), k1 R⟩
  | new tag ys =>
    simp only [Copies.rhs, Counted.rhs, Agrees]
    refine ⟨new_ok tag g, ?_, Keeps.new _⟩
    refine Rep.of_all (o := ⟨1, tag, ys.map env⟩) (Heap.at_new _ _) (All2.of_map fun y m => ?_)
    exact (Keeps.new (R := [env y]) _).rep (rep y (by simp [Rhs.takes, m])) (.root (by simp))
  | set y i z =>
    have ry := rep y (by simp [Rhs.takes])
    have ri := rep i (by simp [Rhs.lends])
    have rz := rep z (by simp [Rhs.takes])
    simp only [Copies.rhs, Counted.rhs]
    cases ey : te y <;> cases ei : te i <;> simp only [Agrees]
    rename_i tag ts n
    rw [ey] at ry; rw [ei] at ri
    obtain ⟨l, o, el, a, et, all⟩ := ry.node_inv
    have g : Good H (.ref l :: env z :: R) := by simpa [Rhs.takes, el] using g
    obtain ⟨l', H', e1, a1, g1, k1, all1, rz1⟩ := unshare_rep g a all rz
    rw [ri.int_inv, el]
    simp only [e1, a1]
    rcases nth_both all1 n with ⟨e, e'⟩ | ⟨t, w, e, e', _⟩
    · simp [e, e']
    · have ew := nth_some e'
      obtain ⟨g2, k2⟩ := change_ok (add := [env z]) (out := [w])
        (fs := o.fields.set n.toNat (env z)) g1 a1 rfl (perm_set _ ew)
      obtain ⟨H3, e3, g3, k3⟩ := dec_ok (g2.perm (.swap _ _ _))
      simp only [e, e', e3, Res.of, Option.map_some]
      refine ⟨g3, ?_, ((k1.trans (k2 R fun w m => by simp [m])).trans
        (k3.mono fun w m => by simp [m]))⟩
      refine k3.rep ?_ (.root (by simp))
      subst et
      refine Rep.of_all (o := { o with count := 1, fields := o.fields.set n.toNat (env z) })
        (by simp [Heap.at_put _ _ (Heap.at_lt a1)]) ?_
      have up : ∀ t w, w ∈ env z :: o.fields → Rep H' t w → Rep _ t w := fun t w m r =>
        (k2 [w] fun v mv => by
          simp only [List.mem_singleton] at mv; subst mv
          rcases List.mem_cons.1 m with e | m
          · simp [e]
          · simp [Heap.mem_held a1 m]).rep r (.root (by simp))
      have all2 : All2 (Rep _) ts o.fields := ⟨all1.1, fun j t w e e' =>
        up t w (List.mem_cons_of_mem _ (List.mem_of_getElem? e')) (all1.2 j t w e e')⟩
      exact all2.set_both (up _ _ List.mem_cons_self rz1)
  | push y z =>
    have ry := rep y (by simp [Rhs.takes])
    have rz := rep z (by simp [Rhs.takes])
    simp only [Copies.rhs, Counted.rhs]
    cases ey : te y <;> simp only [Agrees]
    rename_i tag ts
    rw [ey] at ry
    obtain ⟨l, o, el, a, et, all⟩ := ry.node_inv
    have g : Good H (.ref l :: env z :: R) := by simpa [Rhs.takes, el] using g
    obtain ⟨l', H', e1, a1, g1, k1, all1, rz1⟩ := unshare_rep g a all rz
    rw [el]
    simp only [e1, a1]
    obtain ⟨g2, k2⟩ := change_ok (add := [env z]) (out := [])
      (fs := o.fields ++ [env z]) g1 a1 rfl (by simp)
    refine ⟨g2, ?_, k1.trans (k2 R fun w m => by simp [m])⟩
    subst et
    refine Rep.of_all (o := { o with count := 1, fields := o.fields ++ [env z] })
      (by simp [Heap.at_put _ _ (Heap.at_lt a1)]) ?_
    have up : ∀ t w, w ∈ env z :: o.fields → Rep H' t w → Rep _ t w := fun t w m r =>
      (k2 [w] fun v mv => by
        simp only [List.mem_singleton] at mv; subst mv
        rcases List.mem_cons.1 m with e | m
        · simp [e]
        · simp [Heap.mem_held a1 m]).rep r (.root (by simp))
    exact All2.append ⟨all1.1, fun j t w e e' =>
      up t w (List.mem_cons_of_mem _ (List.mem_of_getElem? e')) (all1.2 j t w e e')⟩
      (All2.cons (up _ _ (by simp) rz1) All2.nil)
  | call f ys =>
    simp only [Rhs.fits, Option.map_eq_some_iff] at fits
    obtain ⟨bs, e, len⟩ := fits
    simp only [Rhs.takes, Rhs.lends, Sigs.args, e] at g lent rep
    refine calls f _ _ H R (fun bs' e' => ?_) (All2.of_map fun y m => rep y (mem_pick len m))
    rw [e] at e'; cases e'
    rw [pick_map, pick_map]
    exact ⟨g, fun w m => by
      obtain ⟨y, my, rfl⟩ := List.mem_map.1 m; exact lent y my⟩

theorem isTag_ok {H t v w} (r : Rep H v w) :
    Counted.isTag H t w = some (Copies.isTag t v) := by
  cases r with
  | int n => rfl
  | node a _ _ => simp [Counted.isTag, Copies.isTag, a]

theorem upd_same {α} (env : Name → α) (x v) : upd env x v x = v := by simp [upd]

theorem upd_other {α} (env : Name → α) {x y : Name} (v) (h : y ≠ x) : upd env x v y = env y := by
  simp [upd, h]

theorem upd_map {α} (env : Name → α) {x : Name} (v) {xs : List Name} (h : x ∉ xs) :
    xs.map (upd env x v) = xs.map env :=
  List.map_congr_left fun _ m => upd_other env v fun e => h (e ▸ m)

theorem code_ok (calls : CallsOk S tc wc) {B O c} (b : Balanced S B O c) :
    ∀ {te : Name → Tree} {env : Name → Word} {H R}, Good H (O.map env ++ R) →
      (∀ x ∈ B ++ O, Rep H (te x) (env x)) → (∀ x ∈ B, Reach H R (env x)) →
      Agrees R H (Copies.code tc c te) (Counted.code wc c env H) := by
  -- After a step that set `x`, with `O'` still owned.
  have next : ∀ {B O' x k}, (∀ {te : Name → Tree} {env : Name → Word} {H R},
        Good H ((x :: O').map env ++ R) → (∀ y ∈ B ++ x :: O', Rep H (te y) (env y)) →
        (∀ y ∈ B, Reach H R (env y)) →
        Agrees R H (Copies.code tc k te) (Counted.code wc k env H)) →
      x ∉ B ++ O' → ∀ {te : Name → Tree} {env : Name → Word} {H H' R t w},
      (∀ y ∈ B ++ O', Rep H (te y) (env y)) → (∀ y ∈ B, Reach H R (env y)) →
      Good H' (w :: (O'.map env ++ R)) → Rep H' t w → Keeps (O'.map env ++ R) H H' →
      Agrees R H' (Copies.code tc k (upd te x t)) (Counted.code wc k (upd env x w) H') := by
    intro B O' x k ih fresh te env H H' R t w rep lent g r keep
    simp only [List.mem_append, not_or] at fresh
    have other : ∀ y ∈ B ++ O', y ≠ x := fun y m e => by
      subst e; simp [fresh.1, fresh.2] at m
    have old : ∀ y ∈ B ++ O', Rep H' (te y) (env y) := fun y m => by
      refine keep.rep (rep y m) ?_
      rcases List.mem_append.1 m with m | m
      · exact (lent y m).mono fun w m => by simp [m]
      · exact .root (List.mem_append_left _ (List.mem_map_of_mem m))
    refine ih ?_ (fun y m => ?_) fun y m => ?_
    · simpa [upd_same, upd_map _ _ fresh.2] using g
    · by_cases e : y = x
      · subst e; rw [upd_same, upd_same]; exact r
      · have m : y ∈ B ++ O' := by simpa [e] using m
        rw [upd_other _ _ e, upd_other _ _ e]; exact old y m
    · rw [upd_other _ _ (other y (List.mem_append_left _ m))]
      exact (keep.mono fun w m => by simp [m]).reach (lent y m)
  induction b with
  | @ret B x =>
    intro te env H R g rep lent
    exact ⟨g, rep x (by simp), .refl _ _⟩
  | @inc B O x k m _ ih =>
    intro te env H R g rep lent
    have there : env x ∈ (O.map env ++ R) ++ H.held := by
      rcases List.mem_append.1 m with m | m
      · exact ((lent x m).mono fun w m => by simp [m]).mem
      · simp only [List.mem_append]; exact .inl (.inl (List.mem_map_of_mem m))
    obtain ⟨H', e, g', k'⟩ := inc_ok g there
    simp only [Copies.code, Counted.code, e, Res.of, Res.bind]
    refine (ih g' (fun y my => ?_) fun y my => (k' R).reach (lent y my)).after (k' R)
    refine (k' [env y]).rep (rep y ?_) (.root (by simp))
    simp only [List.mem_append, List.mem_cons] at my m ⊢
    rcases my with my | rfl | my
    · exact .inl my
    · exact m
    · exact .inr my
  | @dec B O O' x k p _ ih =>
    intro te env H R g rep lent
    have g : Good H (env x :: (O'.map env ++ R)) := g.perm ((p.map env).append_right R)
    obtain ⟨H', e, g', k'⟩ := dec_ok g
    have kR : Keeps R H H' := k'.mono fun w m => by simp [m]
    simp only [Copies.code, Counted.code, e, Res.of, Res.bind]
    refine (ih g' (fun y my => ?_) fun y my => kR.reach (lent y my)).after kR
    refine k'.rep (rep y ?_) ?_
    · simp only [List.mem_append] at my ⊢
      exact my.imp id fun m => p.mem_iff.2 (List.mem_cons_of_mem _ m)
    · rcases List.mem_append.1 my with m | m
      · exact (lent y m).mono fun w m => by simp [m]
      · exact .root (List.mem_append_left _ (List.mem_map_of_mem m))
  | @set B O O' x r k np fits p lends fresh _ ih =>
    intro te env H R g rep lent
    have g : Good H ((r.takes S).map env ++ (O'.map env ++ R)) := by
      refine g.perm ((p.map env).append_right R |>.trans ?_)
      simp
    have old : ∀ y ∈ B ++ O', Rep H (te y) (env y) := fun y m => rep y (by
      simp only [List.mem_append] at m ⊢
      exact m.imp id fun m => p.mem_iff.2 (List.mem_append_right _ m))
    have reach : ∀ y ∈ B ++ O', Reach H (O'.map env ++ R) (env y) := fun y m => by
      rcases List.mem_append.1 m with m | m
      · exact (lent y m).mono fun w m => by simp [m]
      · exact .root (List.mem_append_left _ (List.mem_map_of_mem m))
    have h := rhs_ok calls np fits g (fun y m => reach y (lends y m)) fun y m => by
      rcases List.mem_append.1 m with m | m
      · exact rep y (List.mem_append_right _ (p.mem_iff.2 (List.mem_append_left _ m)))
      · exact old y (lends y m)
    exact h.bind (fun w m => by simp [m]) fun t w H' g' r' k' => next ih fresh old lent g' r' k'
  | @peek B O x y i k my mi fresh _ ih =>
    intro te env H R g rep lent
    have ry := rep y (List.mem_append_left _ my)
    have ri := rep i mi
    simp only [Copies.code, Counted.code, Copies.rhs, Counted.rhs]
    cases ey : te y <;> cases ei : te i <;> simp only [Res.bind, Agrees]
    rename_i tag ts n
    rw [ey] at ry; rw [ei] at ri
    obtain ⟨l, o, el, a, _, all⟩ := ry.node_inv
    rw [ri.int_inv, el]
    simp only [a]
    rcases nth_both all n with ⟨e, e'⟩ | ⟨t, w, e, e', r⟩
    · simp [e, e', Res.of]
    · simp only [e, e', Res.of, Option.map_some]
      have rw' : Reach H R w :=
        .field (el ▸ lent y my) a (List.mem_of_getElem? (nth_some e'))
      simp only [List.mem_append, not_or] at fresh
      refine ih ?_ (fun z m => ?_) fun z m => ?_
      · rw [upd_map _ _ fresh.2]; exact g
      · by_cases c : z = x
        · subst c; rw [upd_same, upd_same]; exact r
        · rw [upd_other _ _ c, upd_other _ _ c]
          exact rep z (by simpa [c] using m)
      · by_cases c : z = x
        · subst c; rw [upd_same]; exact rw'
        · rw [upd_other _ _ c]
          exact lent z (by simpa [c] using m)
  | @test B O x t a b m _ _ iha ihb =>
    intro te env H R g rep lent
    simp only [Copies.code, Counted.code, isTag_ok (rep x m)]
    cases Copies.isTag t (te x)
    · exact ihb g rep lent
    · exact iha g rep lent
  | @block B O O₁ O₂ x c k p _ fresh _ ihc ihk =>
    intro te env H R g rep lent
    have g : Good H (O₁.map env ++ (O₂.map env ++ R)) := by
      refine g.perm ((p.map env).append_right R |>.trans ?_)
      simp
    have sub : ∀ y ∈ B ++ O₂, y ∈ B ++ O := fun y m => by
      simp only [List.mem_append] at m ⊢
      exact m.imp id fun m => p.mem_iff.2 (List.mem_append_right _ m)
    refine (ihc g (fun y m => ?_) fun y m => ?_).bind (fun w m => by simp [m])
      fun t w H' g' r' k' => next ihk fresh (fun y m => rep y (sub y m)) lent g' r' k'
    · simp only [List.mem_append] at m
      rcases m with (m | m) | m
      · exact rep y (sub y (by simp [m]))
      · exact rep y (by simp [m])
      · exact rep y (List.mem_append_right _ (p.mem_iff.2 (by simp [m])))
    · rcases List.mem_append.1 m with m | m
      · exact .root (List.mem_append_left _ (List.mem_map_of_mem m))
      · exact (lent y m).mono fun w m => by simp [m]
end

/-- Calls of a balanced program agree, however deep they go. -/
theorem calls_ok {P : Prog} (b : P.Balanced) :
    ∀ n, CallsOk (sigs P) (Copies.call P n) (Counted.call P n)
  | 0 => fun _ _ _ _ _ _ _ => trivial
  | n + 1 => by
    intro f ts ws H R own all
    simp only [Copies.call, Counted.call]
    cases e : P[f]? with
    | none => simp [Agrees]
    | some g =>
      simp only [all.1]
      by_cases len : ws.length = g.owned.length
      · simp only [len, ite_true]
        obtain ⟨good, lent⟩ := own g.owned (by simp [sigs, e])
        have names : ∀ m, (g.params m).map (args (.int 0) ws) = pick m g.owned ws := fun m => by
          rw [Fun.params, ← pick_map, ← len, args_range]
        refine code_ok (calls_ok b n) (b g (List.mem_of_getElem? e)) ?_ (fun x _ => ?_)
          fun x m => lent _ ?_
        · rw [names]; exact good
        · simp only [args]
          cases et : ts[x]? with
          | none =>
            have : ws[x]? = none := by
              rw [List.getElem?_eq_none_iff] at *; have := all.1; omega
            simp only [this]; exact .int 0
          | some t => obtain ⟨w, e', r⟩ := all.get_left et; simp only [e']; exact r
        · rw [← names]; exact List.mem_map_of_mem m
      · simp [len, Agrees]

/-- A word stands for one tree. -/
theorem Rep.one {H t w} (h : Rep H t w) : ∀ {t'}, Rep H t' w → t = t' := by
  induction h with
  | int n => intro t' h'; cases h'; rfl
  | node a len _ ih =>
    intro t' h'
    cases h' with
    | node a' len' all' =>
      rw [a] at a'; cases a'
      congr 1
      apply List.ext_getElem (by omega)
      intro i h1 h2
      have e := List.getElem?_eq_getElem (len ▸ h1)
      exact ih i _ _ (List.getElem?_eq_getElem h1) e
        (all' i _ _ (List.getElem?_eq_getElem h2) e)

theorem sizes_bounded (H : Heap) : ∀ n, ∃ N, ∀ l < n, ∀ t, Rep H t (.ref l) → sizeOf t ≤ N
  | 0 => ⟨0, fun _ h => by omega⟩
  | n + 1 => by
    obtain ⟨N, h⟩ := sizes_bounded H n
    by_cases c : ∃ t, Rep H t (.ref n)
    · obtain ⟨t, r⟩ := c
      refine ⟨max N (sizeOf t), fun l lt t' r' => ?_⟩
      by_cases e : l = n
      · subst e; rw [r'.one r]; omega
      · have := h l (by omega) t' r'; omega
    · refine ⟨N, fun l lt t' r' => ?_⟩
      by_cases e : l = n
      · subst e; exact absurd ⟨t', r'⟩ c
      · exact h l (by omega) t' r'

/-- When nothing is held from outside, no object is there: each would be held
by another, whose tree is bigger, and so on without end. -/
theorem nothing_left {H} (g : Good H []) (l) : H.at l = none := by
  cases a : H.at l with
  | none => rfl
  | some o =>
    exfalso
    have climb : ∀ k, ∃ l t, Rep H t (.ref l) ∧ k ≤ sizeOf t := by
      intro k
      induction k with
      | zero => obtain ⟨t, r⟩ := g.tree l o a; exact ⟨l, t, r, by omega⟩
      | succ k ih =>
        obtain ⟨l, t, r, le⟩ := ih
        have ⟨o, a⟩ : ∃ o, H.at l = some o := by cases r with | node a _ _ => exact ⟨_, a⟩
        have c := g.count l o a
        rw [c.1] at c
        obtain ⟨l', o', a', m⟩ := Heap.held_by (List.count_pos_iff.1 c.2)
        obtain ⟨t', r'⟩ := g.tree l' o' a'
        refine ⟨l', t', r', ?_⟩
        cases r' with
        | node a'' len all =>
          rw [a'] at a''; cases a''
          obtain ⟨i, e⟩ := List.mem_iff_getElem?.1 m
          have lt := (List.getElem?_eq_some_iff.1 e).1
          have e2 := List.getElem?_eq_getElem (len.symm ▸ lt)
          have := (all i _ _ e2 e).one r
          have := List.sizeOf_lt_of_mem (List.mem_of_getElem? (this ▸ e2))
          simp; omega
    obtain ⟨N, b⟩ := sizes_bounded H H.length
    obtain ⟨l, t, r, le⟩ := climb (N + 1)
    have lt : l < H.length := by cases r with | node a _ _ => exact Heap.at_lt a
    have := b l lt t r
    omega

/-- **Counting is right.** -/
theorem counting_is_right {P : Prog} (b : P.Balanced) {n f : Nat} :
    match Copies.call P n f [] with
    | .ok t => ∃ w H, Counted.call P n f [] [] = .ok (w, H) ∧ Rep H t w ∧
        ∃ H', Counted.dec H w = some H' ∧ ∀ l, H'.at l = none
    | .panic => Counted.call P n f [] [] = .panic
    | .timeout => Counted.call P n f [] [] = .timeout
    | .wrong => True := by
  have empty : Good [] [] := ⟨fun l o a => by simp [Heap.at] at a,
    fun l m => by simp [Heap.held] at m, fun l o a => by simp [Heap.at] at a⟩
  have pk : ∀ m bs, pick m bs ([] : List Word) = [] := fun m bs => by cases bs <;> rfl
  have h := calls_ok b n f [] [] [] [] (fun bs _ => by simp [pk, empty]) All2.nil
  cases e : Copies.call P n f [] with
  | ok t =>
    cases e' : Counted.call P n f [] [] with
    | ok p =>
      obtain ⟨w, H⟩ := p
      rw [e, e'] at h
      obtain ⟨H', d, g', _⟩ := dec_ok h.1
      exact ⟨w, H, rfl, h.2.1, H', d, nothing_left g'⟩
    | _ => rw [e, e'] at h; exact h.elim
  | wrong => trivial
  | _ =>
    cases e' : Counted.call P n f [] [] <;> rw [e, e'] at h <;> first | rfl | exact h.elim

end HexCore.Counts
