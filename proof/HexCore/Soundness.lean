import HexCore.Values

/-!
# A well-typed program does not get stuck

`StateOk` says that a state of the machine fits together: the value being
computed has the type the stack waits for. One step from such a state is
never stuck (progress) and leads to such a state (preservation); `step_ok`
proves the two together.
-/

namespace HexCore

variable {D : Decls} {S : List Ty}

/-! ## States that fit together -/

def ArmsOk (D : Decls) (Γ : Ctx) (ρ : Option Ty) (u : Ty) (arms : List (Pat × Option Expr × Expr))
    (t : Ty) : Prop :=
  ∀ p g b, (p, g, b) ∈ arms → ∃ bs : List Ty, PatsOk D [p] [u] bs ∧
    (∀ g', g = some g' → HasType D letRule (bs.map Ty.mono ++ Γ) ρ g' .bool) ∧
    HasType D letRule (bs.map Ty.mono ++ Γ) ρ b t

/-- An arm without a guard matches `v`. -/
def Hit (v : Val) (arms : List (Pat × Option Expr × Expr)) : Prop :=
  ∃ p b, (p, none, b) ∈ arms ∧ (p.matches v).isSome

/-- `StackOk K t ρ`: the frames `K` wait for a value of type `t`, the nearest
function on it returns `ρ`, and the whole gives a value of type `T`. -/
inductive StackOk (D : Decls) (S : List Ty) (T : Ty) : List Frame → Ty → Option Ty → Prop
  | nil : StackOk D S T [] T none
  | args {o done env rest K Γ ρ θ us u t} {ts : List Ty} : EnvOk D S θ env Γ →
      ValsOk D S done us → All2 (HasType D letRule Γ ρ) rest ts →
      OpOk D o (us ++ u :: ts.map (Ty.subst θ)) t → StackOk D S T K t (ρ.map (Ty.subst θ)) →
      StackOk D S T (.args o done env rest :: K) u (ρ.map (Ty.subst θ))
  | ite {env a b K Γ ρ θ t} : EnvOk D S θ env Γ → HasType D letRule Γ ρ a t →
      HasType D letRule Γ ρ b t → StackOk D S T K (t.subst θ) (ρ.map (Ty.subst θ)) →
      StackOk D S T (.ite env a b :: K) .bool (ρ.map (Ty.subst θ))
  | switch {env arms K Γ ρ θ u t} : EnvOk D S θ env Γ → ArmsOk D Γ ρ u arms t →
      Covers D ((arms.filter (·.2.1.isNone)).map fun a => [a.1]) [u] →
      StackOk D S T K (t.subst θ) (ρ.map (Ty.subst θ)) →
      StackOk D S T (.switch env arms :: K) (u.subst θ) (ρ.map (Ty.subst θ))
  | guard {v inner body env arms K Γ' Γ ρ θ u t} : ValOk D S v (u.subst θ) →
      EnvOk D S θ inner Γ' → HasType D letRule Γ' ρ body t →
      EnvOk D S θ env Γ → ArmsOk D Γ ρ u arms t → Hit v arms →
      StackOk D S T K (t.subst θ) (ρ.map (Ty.subst θ)) →
      StackOk D S T (.guard v inner body env arms :: K) .bool (ρ.map (Ty.subst θ))
  | letIn {env p rest K Γ ρ θ u t} {bs : List Ty} : EnvOk D S θ env Γ → PatsOk D [p] [u] bs →
      Covers D [[p]] [u] → HasType D letRule (bs.map Ty.mono ++ Γ) ρ rest t →
      StackOk D S T K (t.subst θ) (ρ.map (Ty.subst θ)) →
      StackOk D S T (.letIn env p rest :: K) (u.subst θ) (ρ.map (Ty.subst θ))
  | call {K t ρ} : StackOk D S T K t ρ → StackOk D S T (.call :: K) t (some t)
  | ret {K t u} : StackOk D S T K u (some t) → StackOk D S T (.ret :: K) t (some t)
  | update {l K t ρ} : S[l]? = some t → StackOk D S T K t ρ → StackOk D S T (.update l :: K) t ρ

inductive CtrlOk (D : Decls) (S : List Ty) (T : Ty) : Ctrl → List Frame → Prop
  | eval {env e K Γ ρ θ t} : EnvOk D S θ env Γ → HasType D letRule Γ ρ e t →
      StackOk D S T K (t.subst θ) (ρ.map (Ty.subst θ)) → CtrlOk D S T (.eval env e) K
  | value {v K t ρ} : ValOk D S v t → StackOk D S T K t ρ → CtrlOk D S T (.value v) K
  | returning {v K t u} : ValOk D S v t → StackOk D S T K u (some t) →
      CtrlOk D S T (.returning v) K

/-- The state fits together, and the program gives a value of type `T`. -/
def StateOk (D : Decls) (T : Ty) (s : State) : Prop :=
  ∃ S, ValsOk D S s.store S ∧ CtrlOk D S T s.ctrl s.stack

/-- What may come of a step. -/
def Fine (D : Decls) (T : Ty) : Outcome → Prop
  | .next s => StateOk D T s
  | .done v => ∃ S, ValOk D S v T
  | .panicked => True
  | .stuck => False

theorem StackOk.more {T K t ρ} (h : StackOk D S T K t ρ) (S') : StackOk D (S ++ S') T K t ρ := by
  induction h with
  | nil => exact .nil
  | args a b c d _ ih => exact .args (EnvOk.more a S') (ValsOk.more b S') c d ih
  | ite a b c _ ih => exact .ite (EnvOk.more a S') b c ih
  | switch a b c _ ih => exact .switch (EnvOk.more a S') b c ih
  | guard v a b c d e _ ih => exact .guard (v.more S') (EnvOk.more a S') b (EnvOk.more c S') d e ih
  | letIn a b c d _ ih => exact .letIn (EnvOk.more a S') b c d ih
  | call _ ih => exact .call ih
  | ret _ ih => exact .ret ih
  | update a _ ih =>
    refine .update ?_ ih
    rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp a).1]; exact a

/-! ## Values that are only built -/

theorem OpOk.subst {o ts t} (h : OpOk D o ts t) (θ : Nat → Ty) :
    OpOk D o (ts.map (Ty.subst θ)) (t.subst θ) := by
  cases h with
  | call => simpa [Ty.subst] using OpOk.call
  | tuple => simpa [Ty.subst] using OpOk.tuple
  | array h =>
    simp only [Ty.subst, List.map_cons, List.map_nil]
    refine .array fun u hu => ?_
    simp only [List.mem_map] at hu
    obtain ⟨w, hw, rfl⟩ := hu
    rw [h w hw]
  | @ctor n k d pl as hd hk ha =>
    have : (pl.map (Ty.subst (Ty.inst as))).map (Ty.subst θ) =
        pl.map (Ty.subst (Ty.inst (as.map (Ty.subst θ)))) := by
      rw [List.map_map]; exact List.map_congr_left fun u _ => Ty.subst_inst θ as u
    rw [this]
    simp only [Ty.subst]
    exact .ctor hd hk (by simpa using ha)
  | prim h =>
    refine .prim ?_
    cases h <;> simp only [Ty.subst, List.map_cons, List.map_nil] <;> constructor

/-- The value of an operation that only builds one. -/
theorem build_ok {o ts t vs} (h : OpOk D o ts t) (c : o.isConst) (hv : ValsOk D S vs ts) :
    ∃ v, o.build vs = some v ∧ ValOk D S v t := by
  cases h with
  | call => simp [Op.isConst] at c
  | tuple => exact ⟨_, rfl, .tuple hv.1 hv.2 rfl⟩
  | @array ts t h =>
    refine ⟨_, rfl, .array (fun v m => ?_) rfl⟩
    obtain ⟨i, hi⟩ := List.getElem?_of_mem m
    obtain ⟨u, hu, k⟩ := hv.get_left hi
    rw [h u (List.mem_of_getElem? hu)] at k; exact k
  | @ctor n k d pl as hd hk ha =>
    have hv := All2.map_right.mp hv
    exact ⟨_, rfl, .ctor hd hk ha hv.1 hv.2 rfl⟩
  | prim h =>
    cases h <;> simp [Op.isConst] at c <;>
      obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right <;> cases ht.nil_right
    · obtain ⟨n, rfl⟩ := h1.int; exact ⟨_, rfl, .lit rfl⟩
    · obtain ⟨b, rfl⟩ := h1.bool; exact ⟨_, rfl, .lit rfl⟩

theorem const_ok {Γ ρ e t} (h : HasType D letRule Γ ρ e t) (c : e.isConst) {θ env}
    (he : EnvOk D S θ env Γ) : ∃ v, evalConst env e = some v ∧ ValOk D S v (t.subst θ) := by
  induction h with
  | @lit Γ ρ l => exact ⟨_, rfl, .lit (by cases l <;> simp [Lit.ty, Ty.subst])⟩
  | @var Γ ρ i s σ hi ha =>
    obtain ⟨v, hv, k⟩ := he.get_right hi
    refine ⟨v, hv, ?_⟩
    rw [Ty.subst_subst]
    exact k _ fun a m => by rw [ha a m]; simp [Ty.subst]
  | fn l h _ => exact ⟨_, rfl, .clos he.1 (EnvOk.get he) (.fn l h) rfl⟩
  | @op Γ ρ o es ts t l _ ho ih =>
    simp only [Expr.isConst, Bool.and_eq_true] at c
    have key : ∀ (es : List Expr) (ts : List Ty), allConst es → es.length = ts.length →
        (∀ (i : Nat) e u, es[i]? = some e → ts[i]? = some u → e.isConst → EnvOk D S θ env Γ →
          ∃ v, evalConst env e = some v ∧ ValOk D S v (u.subst θ)) →
        ∃ vs, evalConsts env es = some vs ∧ ValsOk D S vs (ts.map (Ty.subst θ)) := by
      intro es
      induction es with
      | nil =>
        intro ts _ l _
        cases ts with
        | nil => exact ⟨[], rfl, All2.nil⟩
        | cons => simp at l
      | cons e es ihs =>
        intro ts c l k
        cases ts with
        | nil => simp at l
        | cons u ts =>
          simp only [allConst, Bool.and_eq_true] at c
          obtain ⟨v, hv, h1⟩ := k 0 e u rfl rfl c.1 he
          obtain ⟨vs, hvs, h2⟩ := ihs ts c.2 (by simpa using l) fun i e u a b =>
            k (i + 1) e u (by simpa using a) (by simpa using b)
          exact ⟨v :: vs, by simp [evalConsts, hv, hvs], .cons h1 h2⟩
    obtain ⟨vs, hvs, k⟩ := key es ts c.2 l fun i e u a b c' he' => ih i e u a b c' he'
    obtain ⟨v, hb, hv⟩ := build_ok (ho.subst θ) c.1 k
    exact ⟨v, by simp [evalConst, hvs, hb], hv⟩
  | _ => simp [Expr.isConst] at c

/-! ## One step -/

variable {T : Ty}

theorem fine {c K M} (hs : ValsOk D S M S) (h : CtrlOk D S T c K) : Fine D T (.next ⟨c, K, M⟩) :=
  ⟨S, hs, h⟩

theorem fn_subst {ps : List Ty} {r : Ty} {θ : Nat → Ty} {qs t}
    (e : Ty.fn qs t = (Ty.fn ps r).subst θ) : qs = ps.map (Ty.subst θ) ∧ t = r.subst θ := by
  simp [Ty.subst] at e; exact ⟨e.2, e.1⟩

/-- Calling a function with values of its parameters' types. -/
theorem enter_ok {f args K M ps t ρ} (hs : ValsOk D S M S) (hf : ValOk D S f (.fn ps t))
    (ha : ValsOk D S args ps) (hK : StackOk D S T K t ρ) : Fine D T (enter f args K M) := by
  generalize e : Ty.fn ps t = u at hf
  cases hf with
  | lit k => rename_i l; subst k; cases l <;> simp [Lit.ty] at e
  | tuple _ _ k => rw [k] at e; simp at e
  | array _ k => rw [k] at e; simp at e
  | ctor _ _ _ _ _ k => rw [k] at e; simp at e
  | loc _ k => rw [k] at e; simp at e
  | clos l h k q =>
    cases k with
    | fn n b =>
      obtain ⟨rfl, rfl⟩ := fn_subst (e.trans q)
      simp only [enter]
      rw [ite_eq_left (by rw [← n, ha.1]; simp)]
      exact fine hs (.eval (EnvOk.mono (EnvOk.of l h) ha) b (.call hK))
  | @recClos env defs i τ _ Γ ts θ l h m k j q =>
    obtain ⟨n, b, hd, w⟩ := recClos_fn m k j
    cases w with
    | fn n b =>
      obtain ⟨rfl, rfl⟩ := fn_subst (e.trans q)
      simp only [enter, hd]
      rw [ite_eq_left (by rw [← n, ha.1]; simp)]
      refine fine hs (.eval (EnvOk.mono (EnvOk.mono (EnvOk.of l h) ?_) ha) b (.call hK))
      exact EnvOk.recs (EnvOk.of l h) m k

theorem apply_ok {o vs ts t K M ρ} (hs : ValsOk D S M S) (h : OpOk D o ts t)
    (hv : ValsOk D S vs ts) (hK : StackOk D S T K t ρ) : Fine D T (o.apply vs K M) := by
  cases h with
  | call =>
    obtain ⟨f, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    exact enter_ok hs h1 ht hK
  | tuple => exact fine hs (.value (.tuple hv.1 hv.2 rfl) hK)
  | array h =>
    obtain ⟨v, e, k⟩ := build_ok (.array h) rfl hv
    simp only [Op.build, Option.some.injEq] at e; subst e
    exact fine hs (.value k hK)
  | ctor a b c =>
    obtain ⟨v, e, k⟩ := build_ok (.ctor a b c) rfl hv
    simp only [Op.build, Option.some.injEq] at e; subst e
    exact fine hs (.value k hK)
  | prim h =>
    cases h with
    | @sharedMake u =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      exact ⟨S ++ [u], (ValsOk.more hs [u]).append (.cons (h1.more [u]) .nil),
        .value (.loc (by simp [hs.1]) rfl) (hK.more [u])⟩
    | sharedGet =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨l, rfl, hl⟩ := h1.place
      obtain ⟨w, hw, k⟩ := All2.get_right hs hl
      simp only [Op.apply, hw]
      exact fine hs (.value k hK)
    | sharedUpdate =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      obtain ⟨f, _, rfl, h2, ht⟩ := ht.cons_inv_right
      cases ht.nil_right
      obtain ⟨l, rfl, hl⟩ := h1.place
      obtain ⟨w, hw, k⟩ := All2.get_right hs hl
      simp only [Op.apply, hw]
      exact enter_ok hs h2 (.cons k .nil) (.update hl hK)
    | neg =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨n, rfl⟩ := h1.int
      exact fine hs (.value (.lit rfl) hK)
    | not =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨b, rfl⟩ := h1.bool
      exact fine hs (.value (.lit rfl) hK)
    | panic =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨s, rfl⟩ := h1.string
      exact trivial
    | length =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨vs, rfl, _⟩ := h1.elems
      exact fine hs (.value (.lit rfl) hK)
    | unsafeGet =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      obtain ⟨w, _, rfl, h2, ht⟩ := ht.cons_inv_right
      cases ht.nil_right
      obtain ⟨vs, rfl, hx⟩ := h1.elems
      obtain ⟨i, rfl⟩ := h2.int
      simp only [Op.apply, Prim.pure]
      by_cases neg : i < 0
      · simp only [neg, ite_true]; trivial
      · simp only [neg, ite_false]
        cases e : vs[i.toNat]? with
        | none => trivial
        | some x => exact fine hs (.value (hx x (List.mem_of_getElem? e)) hK)
    | div =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      obtain ⟨w, _, rfl, h2, ht⟩ := ht.cons_inv_right
      cases ht.nil_right
      obtain ⟨a, rfl⟩ := h1.int
      obtain ⟨b, rfl⟩ := h2.int
      simp only [Op.apply, Prim.pure]
      by_cases z : b = 0
      · simp only [z, ite_true]; trivial
      · simp only [z, ite_false]; exact fine hs (.value (.lit rfl) hK)
    | concat =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      obtain ⟨w, _, rfl, h2, ht⟩ := ht.cons_inv_right
      cases ht.nil_right
      obtain ⟨a, rfl⟩ := h1.string
      obtain ⟨b, rfl⟩ := h2.string
      exact fine hs (.value (.lit rfl) hK)
    | _ =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      obtain ⟨w, _, rfl, h2, ht⟩ := ht.cons_inv_right
      cases ht.nil_right
      obtain ⟨a, rfl⟩ := h1.int
      obtain ⟨b, rfl⟩ := h2.int
      exact fine hs (.value (.lit rfl) hK)

theorem go_ok {o done env rest K M Γ ρ θ us t} {ts : List Ty} (hs : ValsOk D S M S)
    (he : EnvOk D S θ env Γ) (hd : ValsOk D S done us)
    (hr : All2 (HasType D letRule Γ ρ) rest ts) (ho : OpOk D o (us ++ ts.map (Ty.subst θ)) t)
    (hK : StackOk D S T K t (ρ.map (Ty.subst θ))) : Fine D T (o.go done env rest K M) := by
  cases rest with
  | nil =>
    cases hr.nil_left
    exact apply_ok hs (by simpa using ho) hd hK
  | cons e es =>
    obtain ⟨u, ts, rfl, h1, ht⟩ := hr.cons_inv
    exact fine hs (.eval he h1 (.args he hd ht ho hK))

/-- The names a pattern binds, in scope. -/
theorem binds_ok {p v vs u θ env Γ} {bs : List Ty} (hv : ValOk D S v (u.subst θ))
    (hp : PatsOk D [p] [u] bs) (hm : p.matches v = some vs) (he : EnvOk D S θ env Γ) :
    EnvOk D S θ (vs ++ env) (bs.map Ty.mono ++ Γ) :=
  EnvOk.mono he (hp.binds θ [v] vs (.cons hv .nil) (by simp [matchesAll, hm]))

theorem pick_ok {v env K M Γ ρ θ u t} (hs : ValsOk D S M S) (hv : ValOk D S v (u.subst θ))
    (he : EnvOk D S θ env Γ) (hK : StackOk D S T K (t.subst θ) (ρ.map (Ty.subst θ))) :
    ∀ arms, ArmsOk D Γ ρ u arms t → Hit v arms → Fine D T (pick v env K M arms)
  | [], _, ⟨_, _, h, _⟩ => by simp at h
  | (p, g, b) :: arms, ha, hit => by
    have rest : ArmsOk D Γ ρ u arms t := fun p g b m => ha p g b (by simp [m])
    have later : (p.matches v = none ∨ g ≠ none) → Hit v arms := by
      intro h
      obtain ⟨p', b', m, k⟩ := hit
      simp only [List.mem_cons, Prod.mk.injEq] at m
      rcases m with ⟨rfl, rfl, _⟩ | m
      · rcases h with h | h
        · simp [h] at k
        · exact absurd rfl h
      · exact ⟨p', b', m, k⟩
    obtain ⟨bs, hp, hg, hb⟩ := ha p g b (by simp)
    simp only [pick]
    cases m : p.matches v with
    | none => exact pick_ok hs hv he hK arms rest (later (.inl m))
    | some vs =>
      have inner := binds_ok hv hp m he
      cases g with
      | none => exact fine hs (.eval inner hb hK)
      | some g =>
        refine fine hs (.eval (t := .bool) inner (hg g rfl) ?_)
        simpa [Ty.subst] using
          StackOk.guard hv inner hb he rest (later (.inr (by simp))) hK

theorem hit_of_covers {v u θ} {arms : List (Pat × Option Expr × Expr)}
    (h : Covers D ((arms.filter (·.2.1.isNone)).map fun a => [a.1]) [u])
    (hv : ValOk D S v (u.subst θ)) : Hit v arms := by
  obtain ⟨row, hr, m⟩ := h.sound θ [v] (.cons hv .nil)
  simp only [List.mem_map, List.mem_filter] at hr
  obtain ⟨⟨p, g, b⟩, ⟨ha, hg⟩, rfl⟩ := hr
  cases g with
  | none => exact ⟨p, b, ha, (matches_cons.mp m).1⟩
  | some => simp at hg

theorem matches_of_covers {p v u θ} (h : Covers D [[p]] [u]) (hv : ValOk D S v (u.subst θ)) :
    ∃ vs, p.matches v = some vs := by
  obtain ⟨row, hr, m⟩ := h.sound θ [v] (.cons hv .nil)
  simp only [List.mem_singleton] at hr; subst hr
  exact Option.isSome_iff_exists.mp (matches_cons.mp m).1

/-- Progress and preservation: from a state that fits together a step is
never stuck, and what it leads to fits together. -/
theorem step_ok {s} (h : StateOk D T s) : Fine D T (step s) := by
  obtain ⟨c, K, M⟩ := s
  obtain ⟨S, hs, hc⟩ := h
  simp only at hs hc
  cases hc with
  | @eval env e _ Γ ρ θ t he ht hK =>
    cases ht with
    | @lit _ _ l => exact fine hs (.value (.lit (by cases l <;> simp [Lit.ty, Ty.subst])) hK)
    | var hi ha =>
      obtain ⟨v, hv, k⟩ := const_ok (.var (ρ := ρ) hi ha) rfl he
      simp only [evalConst] at hv
      simp only [step, hv]
      exact fine hs (.value k hK)
    | fn l h => exact fine hs (.value (.clos he.1 (EnvOk.get he) (.fn l h) rfl) hK)
    | op l h ho =>
      exact go_ok hs he All2.nil ⟨l, h⟩ (by simpa using ho.subst θ) hK
    | ite hc ha hb =>
      exact fine hs (.eval he hc (by simpa [Ty.subst] using StackOk.ite he ha hb hK))
    | @switch _ _ _ _ _ _ bss hv hp hg hb hcov =>
      refine fine hs (.eval he hv (.switch he ?_ hcov hK))
      intro p g b m
      obtain ⟨i, hi⟩ := List.getElem?_of_mem m
      exact ⟨bss i, hp i p g b hi, fun g' e => hg i p g' b (e ▸ hi), hb i p g b hi⟩
    | @letIn _ _ p e rest u vs _ bs hv hp hcov hR hb =>
      simp only [step]
      split
      · rename_i c
        obtain ⟨v, hev, k⟩ := const_ok hv c he
        obtain ⟨xs, m⟩ := matches_of_covers hcov k
        simp only [hev, bindTo, m]
        refine fine hs (.eval (EnvOk.generic he fun σ hσ => ?_) hb hK)
        have k : ValOk D S v (u.subst σ) := by
          rcases hR with rfl | ⟨_, free⟩
          · rw [hσ.nil]; exact k
          · obtain ⟨v', hev', k'⟩ := const_ok hv c (EnvOk.agree he free hσ)
            rw [hev] at hev'; cases hev'; exact k'
        exact hp.binds σ [v] xs (.cons k .nil) (by simp [matchesAll, m])
      · rename_i c
        rcases hR with rfl | ⟨c', _⟩
        · exact fine hs (.eval he hv (.letIn he hp hcov hb hK))
        · exact absurd c' c
    | @letRec _ _ defs rest vs _ ts l h free hb =>
      refine fine hs (.eval (EnvOk.generic he fun σ hσ => ?_) hb hK)
      exact EnvOk.recs (EnvOk.agree he free hσ) l h
    | ret h => exact fine hs (.eval he h (.ret hK))
  | value hv hK =>
    cases hK with
    | nil => exact ⟨S, hv⟩
    | args he hd hr ho hK => exact go_ok hs he (hd.append (.cons hv .nil)) hr (by simpa using ho) hK
    | ite he ha hb hK =>
      obtain ⟨b, rfl⟩ := hv.bool
      cases b
      · exact fine hs (.eval he hb hK)
      · exact fine hs (.eval he ha hK)
    | switch he ha hc hK => exact pick_ok hs hv he hK _ ha (hit_of_covers hc hv)
    | guard hw hi hb he ha hit hK =>
      obtain ⟨b, rfl⟩ := hv.bool
      cases b
      · exact pick_ok hs hw he hK _ ha hit
      · exact fine hs (.eval hi hb hK)
    | letIn he hp hc hb hK =>
      obtain ⟨vs, m⟩ := matches_of_covers hc hv
      simp only [step, bindTo, m]
      exact fine hs (.eval (binds_ok hv hp m he) hb hK)
    | call hK => exact fine hs (.value hv hK)
    | ret hK => exact fine hs (.returning hv hK)
    | update h hK =>
      obtain ⟨w, hw, _⟩ := All2.get_right hs h
      simp only [step, (List.getElem?_eq_some_iff.mp hw).1, ite_true]
      exact ⟨S, All2.set hs h hv, .value hv hK⟩
  | returning hv hK =>
    generalize e : some _ = ρ at hK
    cases hK with
    | nil => simp at e
    | args _ _ _ _ hK => rw [← e] at hK; exact fine hs (.returning hv hK)
    | call hK => cases e; exact fine hs (.value hv hK)
    | ret hK => cases e; exact fine hs (.returning hv hK)
    | update _ hK => cases e; exact fine hs (.returning hv hK)
    | _ => rename_i hK; rw [← e] at hK; exact fine hs (.returning hv hK)

/-! ## The theorems -/

theorem init_ok {e t} (h : HasType D letRule [] none e t) : StateOk D t (init e) :=
  ⟨[], All2.nil, .eval (θ := Ty.var) EnvOk.nil h (by rw [Ty.subst_var]; exact .nil)⟩

/-- **Preservation.** -/
theorem preservation {s s'} (h : StateOk D T s) (st : step s = .next s') : StateOk D T s' := by
  have := step_ok h; rwa [st] at this

/-- **Progress.** -/
theorem progress {s} (h : StateOk D T s) : step s ≠ .stuck := by
  intro st; have := step_ok h; rwa [st] at this

theorem steps_ok {s s'} (h : StateOk D T s) (st : Steps s s') : StateOk D T s' := by
  induction st with
  | refl => exact h
  | cons a _ ih => exact ih (preservation h a)

/-- **Soundness.** A program that the rules give a type never gets stuck:
wherever it has come to, it is done, with a value of its type, or it has
panicked, or it can go on. -/
theorem soundness {e t s} (h : HasType D letRule [] none e t) (st : Steps (init e) s) :
    (∃ v S, step s = .done v ∧ ValOk D S v t) ∨ step s = .panicked ∨ ∃ s', step s = .next s' := by
  have := step_ok (steps_ok (init_ok h) st)
  cases e : step s with
  | next s' => exact .inr (.inr ⟨s', rfl⟩)
  | done v => rw [e] at this; obtain ⟨S, k⟩ := this; exact .inl ⟨v, S, rfl, k⟩
  | panicked => exact .inr (.inl rfl)
  | stuck => rw [e] at this; exact this.elim

end HexCore
