import HexCore.Values

/-!
# A well-typed program does not get stuck

`StateOk` says that a state of the machine fits together: the value being
computed has the type the stack waits for. One step from such a state is
never stuck (progress) and leads to such a state (preservation); `step_ok`
proves the two together.
-/

namespace HexCore

variable {D : Decls} {S C : List Ty}

/-- What has the class `c` may be used where `c'` is asked for. -/
inductive Fits : Class → Class → Prop
  | refl {c} : Fits c c
  | forget {runs} : Fits (.kept runs) .plain
  | run {runs} : Fits (.kept runs) .here

theorem Fits.trans {a b c} (h : Fits a b) (k : Fits b c) : Fits a c := by
  cases h with
  | refl => exact k
  | forget => cases k with
    | refl => exact .forget
    | forget => exact .forget
    | run => exact .run
  | run => cases k; exact .run

theorem UseOk.fits {c c' v t} (h : UseOk D S C c v t) (k : Fits c c') : UseOk D S C c' v t := by
  cases k with
  | refl => exact h
  | forget => exact ValOk.forget h
  | run => exact .kept (ValOk.forget h)

/-! ## States that fit together -/

def ArmsOk (D : Decls) (Γ : Ctx) (ρ : Option Ty) (u : Ty) (arms : List (Pat × Option Expr × Expr))
    (t : Ty) : Prop :=
  ∀ p g b, (p, g, b) ∈ arms → ∃ bs : List Ty, PatsOk D [p] [u] bs ∧
    (∀ g', g = some g' → HasType D hexRules (bs.map Ty.mono ++ Γ) ρ .plain g' .bool) ∧
    HasType D hexRules (bs.map Ty.mono ++ Γ) ρ .plain b t

/-- An arm without a guard matches `v`. -/
def Hit (v : Val) (arms : List (Pat × Option Expr × Expr)) : Prop :=
  ∃ p b, (p, none, b) ∈ arms ∧ (p.matches v).isSome

/-- `StackOk D S T C K c t ρ`: while the variables `C` are alive, the frames `K`
wait for a value of type `t` to use as `c` says; the nearest function on it
returns `ρ`; and the whole gives a value of type `T`. The variables of a block
are alive as long as its frame is there. -/
inductive StackOk (D : Decls) (S : List Ty) (T : Ty) :
    List Ty → List Frame → Class → Ty → Option Ty → Prop
  | nil : StackOk D S T [] [] .plain T none
  | args {C o done env rest K Γ ρ θ us c u t c'} {ts : List (Class × Ty)} :
      EnvOk D S C θ env Γ → All2 (fun v t => UseOk D S C t.1 v t.2) done us →
      All2 (fun e t => HasType D hexRules Γ ρ t.1 e t.2) rest ts →
      OpOk D o (us ++ (c, u) :: ts.map fun t => (t.1, t.2.subst θ)) t →
      StackOk D S T C K c' t (ρ.map (Ty.subst θ)) → Fits .plain c' →
      StackOk D S T C (.args o done env rest :: K) c u (ρ.map (Ty.subst θ))
  | ite {C env a b K Γ ρ θ t c'} : EnvOk D S C θ env Γ → HasType D hexRules Γ ρ .plain a t →
      HasType D hexRules Γ ρ .plain b t →
      StackOk D S T C K c' (t.subst θ) (ρ.map (Ty.subst θ)) → Fits .plain c' →
      StackOk D S T C (.ite env a b :: K) .plain .bool (ρ.map (Ty.subst θ))
  | switch {C env arms K Γ ρ θ u t c'} : EnvOk D S C θ env Γ → ArmsOk D Γ ρ u arms t →
      Covers D ((arms.filter (·.2.1.isNone)).map fun a => [a.1]) [u] →
      StackOk D S T C K c' (t.subst θ) (ρ.map (Ty.subst θ)) → Fits .plain c' →
      StackOk D S T C (.switch env arms :: K) .plain (u.subst θ) (ρ.map (Ty.subst θ))
  | guard {C v inner body env arms K Γ' Γ ρ θ u t c'} : ValOk D S [] v (u.subst θ) →
      EnvOk D S C θ inner Γ' → HasType D hexRules Γ' ρ .plain body t →
      EnvOk D S C θ env Γ → ArmsOk D Γ ρ u arms t → Hit v arms →
      StackOk D S T C K c' (t.subst θ) (ρ.map (Ty.subst θ)) → Fits .plain c' →
      StackOk D S T C (.guard v inner body env arms :: K) .plain .bool (ρ.map (Ty.subst θ))
  | letIn {C env p rest K Γ ρ θ u t c'} {bs : List Ty} : EnvOk D S C θ env Γ →
      PatsOk D [p] [u] bs → Covers D [[p]] [u] →
      HasType D hexRules (bs.map Ty.mono ++ Γ) ρ .plain rest t →
      StackOk D S T C K c' (t.subst θ) (ρ.map (Ty.subst θ)) → Fits .plain c' →
      StackOk D S T C (.letIn env p rest :: K) .plain (u.subst θ) (ρ.map (Ty.subst θ))
  | letMut {C env rest K Γ ρ θ u t c'} : EnvOk D S C θ env Γ →
      HasType D hexRules (⟨[], u, .mutable⟩ :: Γ) ρ .plain rest t →
      StackOk D S T C K c' (t.subst θ) (ρ.map (Ty.subst θ)) → Fits .plain c' →
      StackOk D S T C (.letMut env rest :: K) .plain (u.subst θ) (ρ.map (Ty.subst θ))
  | scope {C u K c' t ρ} : StackOk D S T C K c' t ρ → Fits .plain c' →
      StackOk D S T (C ++ [u]) (.scope C.length :: K) .plain t ρ
  | change {C l c K t u ρ c'} : C[l]? = some t → ChangeOk c t u →
      StackOk D S T C K c' .unit ρ → Fits .plain c' →
      StackOk D S T C (.change l c :: K) .plain u ρ
  | whileCond {C env c body K Γ ρ θ t c'} : EnvOk D S C θ env Γ →
      HasType D hexRules Γ ρ .plain c .bool → HasType D hexRules Γ ρ .plain body t →
      StackOk D S T C K c' .unit (ρ.map (Ty.subst θ)) → Fits .plain c' →
      StackOk D S T C (.whileCond env c body :: K) .plain .bool (ρ.map (Ty.subst θ))
  | whileBody {C env c body K Γ ρ θ t u c'} : EnvOk D S C θ env Γ →
      HasType D hexRules Γ ρ .plain c .bool → HasType D hexRules Γ ρ .plain body t →
      StackOk D S T C K c' .unit (ρ.map (Ty.subst θ)) → Fits .plain c' →
      StackOk D S T C (.whileBody env c body :: K) .plain u (ρ.map (Ty.subst θ))
  | call {C K c' t ρ} : StackOk D S T C K c' t ρ → Fits .plain c' →
      StackOk D S T C (.call :: K) .plain t (some t)
  | ret {C K c' t u} : StackOk D S T C K c' u (some t) →
      StackOk D S T C (.ret :: K) .plain t (some t)
  | update {C l K c' t ρ} : S[l]? = some t → StackOk D S T C K c' t ρ → Fits .plain c' →
      StackOk D S T C (.update l :: K) .plain t ρ

inductive CtrlOk (D : Decls) (S C : List Ty) (T : Ty) : Ctrl → List Frame → Prop
  | eval {env e K Γ ρ θ c c' t} : EnvOk D S C θ env Γ → HasType D hexRules Γ ρ c e t →
      Fits c c' → StackOk D S T C K c' (t.subst θ) (ρ.map (Ty.subst θ)) →
      CtrlOk D S C T (.eval env e) K
  | value {v K c t ρ} : UseOk D S C c v t → StackOk D S T C K c t ρ → CtrlOk D S C T (.value v) K
  | returning {v K c t u} : ValOk D S [] v t → StackOk D S T C K c u (some t) →
      CtrlOk D S C T (.returning v) K

/-- The state fits together, and the program gives a value of type `T`. -/
def StateOk (D : Decls) (T : Ty) (s : State) : Prop :=
  ∃ S C, ValsOk D S s.mem.shared S ∧ ValsOk D S s.mem.cells C ∧ CtrlOk D S C T s.ctrl s.stack

/-- What may come of a step. -/
def Fine (D : Decls) (T : Ty) : Outcome → Prop
  | .next s => StateOk D T s
  | .done v => ∃ S, ValOk D S [] v T
  | .panicked => True
  | .stuck => False

theorem get_more {α} {l : Nat} {xs ys : List α} {x} (h : xs[l]? = some x) :
    (xs ++ ys)[l]? = some x := by
  rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp h).1]; exact h

theorem UseOk.more' {c v t} (h : UseOk D S C c v t) (S') : UseOk D (S ++ S') C c v t := by
  simpa using h.more S' []

theorem EnvOk.more' {θ env Γ} (h : EnvOk D S C θ env Γ) (S') : EnvOk D (S ++ S') C θ env Γ := by
  simpa using EnvOk.more h S' []

theorem StackOk.more {T K c t ρ} (h : StackOk D S T C K c t ρ) (S') :
    StackOk D (S ++ S') T C K c t ρ := by
  induction h with
  | nil => exact .nil
  | args a b c d _ f ih =>
    exact .args (EnvOk.more' a S') (b.mono fun _ _ k => k.more' S') c d ih f
  | ite a b c _ f ih => exact .ite (EnvOk.more' a S') b c ih f
  | switch a b c _ f ih => exact .switch (EnvOk.more' a S') b c ih f
  | guard v a b c d e _ f ih =>
    exact .guard (v.more S') (EnvOk.more' a S') b (EnvOk.more' c S') d e ih f
  | letIn a b c d _ f ih => exact .letIn (EnvOk.more' a S') b c d ih f
  | letMut a b _ f ih => exact .letMut (EnvOk.more' a S') b ih f
  | scope _ f ih => exact .scope ih f
  | change a b _ f ih => exact .change a b ih f
  | whileCond a b c _ f ih => exact .whileCond (EnvOk.more' a S') b c ih f
  | whileBody a b c _ f ih => exact .whileBody (EnvOk.more' a S') b c ih f
  | call _ f ih => exact .call ih f
  | ret _ ih => exact .ret ih
  | update a _ f ih => exact .update (get_more a) ih f

/-! ## Operations -/

theorem takes_subst {θ : Nat → Ty} : ∀ {runs ps},
    (takes runs ps).map (fun t => (t.1, t.2.subst θ)) = takes runs (ps.map (Ty.subst θ))
  | [], ps => by simp [takes]
  | _ :: _, [] => rfl
  | b :: bs, p :: ps => by simp [takes, takes_subst (runs := bs)]

theorem OpOk.subst {o ts t} (h : OpOk D o ts t) (θ : Nat → Ty) :
    OpOk D o (ts.map fun t => (t.1, t.2.subst θ)) (t.subst θ) := by
  cases h with
  | call =>
    simp only [List.map_cons, takes_subst, Ty.subst]; exact .call
  | callHere => simpa [Ty.subst, Function.comp_def] using OpOk.callHere (ps := List.map _ _)
  | tuple => simpa [Ty.subst, Function.comp_def] using OpOk.tuple (ts := List.map _ _)
  | array h =>
    simp only [Ty.subst, List.map_cons, List.map_nil]
    refine .array fun u hu => ?_
    simp only [List.mem_map] at hu
    obtain ⟨w, hw, rfl⟩ := hu
    rw [h w hw]
  | @ctor n k d pl as hd hk ha =>
    have : (pl.map fun u => (Class.plain, u.subst (Ty.inst as))).map (fun t => (t.1, t.2.subst θ)) =
        pl.map fun u => (.plain, u.subst (Ty.inst (as.map (Ty.subst θ)))) := by
      rw [List.map_map]
      exact List.map_congr_left fun u _ => by simp [Ty.subst_inst θ as u]
    rw [this]
    simp only [Ty.subst]
    exact .ctor hd hk (by simpa using ha)
  | prim h =>
    rw [List.map_map]
    show OpOk D _ (List.map ((fun u => (Class.plain, u)) ∘ Ty.subst θ) _) _
    rw [← List.map_map]
    refine .prim ?_
    cases h <;> simp only [Ty.subst, List.map_cons, List.map_nil] <;> constructor
  | sharedUpdate => simp only [Ty.subst, List.map_cons, List.map_nil]; exact .sharedUpdate

abbrev UsesOk (D : Decls) (S C : List Ty) : List Val → List (Class × Ty) → Prop :=
  All2 fun v t => UseOk D S C t.1 v t.2

theorem UsesOk.plain {vs} {ts : List Ty} (h : UsesOk D S C vs (ts.map (.plain, ·))) :
    ValsOk D S vs ts :=
  (All2.map_right (f := fun t => (Class.plain, t)) (P := fun v t => UseOk D S C t.1 v t.2)).mp h

/-- The value of an operation that only builds one. -/
theorem build_ok {o ts t vs} (h : OpOk D o ts t) (c : o.isConst) (hv : UsesOk D S C vs ts) :
    ∃ v, o.build vs = some v ∧ ValOk D S [] v t := by
  cases h with
  | call => simp [Op.isConst] at c
  | callHere => simp [Op.isConst] at c
  | sharedUpdate => simp [Op.isConst] at c
  | tuple => have hv := hv.plain; exact ⟨_, rfl, .tuple hv.1 hv.2 rfl⟩
  | array h =>
    refine ⟨_, rfl, .array (fun v m => ?_) rfl⟩
    obtain ⟨i, hi⟩ := List.getElem?_of_mem m
    obtain ⟨u, hu, k⟩ := hv.get_left hi
    rw [h u (List.mem_of_getElem? hu)] at k; exact k
  | ctor hd hk ha =>
    have hv := All2.map_right.mp hv
    exact ⟨_, rfl, .ctor hd hk ha hv.1 hv.2 rfl⟩
  | prim h =>
    have hv := hv.plain
    cases h <;> simp [Op.isConst] at c <;>
      obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right <;> cases ht.nil_right
    · obtain ⟨n, rfl⟩ := h1.int; exact ⟨_, rfl, .lit rfl⟩
    · obtain ⟨b, rfl⟩ := h1.bool; exact ⟨_, rfl, .lit rfl⟩

/-- A closure takes along what it needs. -/
theorem closure_ok {Γ : Ctx} {n body runs ps r θ env M} (hM : ValsOk D S M C)
    (he : EnvOk D S C θ env Γ) (l : ps.length = n)
    (h : HasType D hexRules (params runs ps ++ Γ.inside .plain [] 0) (some r) .plain body r) :
    ∃ env', capture M [] 0 env = some env' ∧
      ValOk D S runs (.clos env' n body) ((Ty.fn ps r).subst θ) := by
  obtain ⟨env', e, k⟩ := capture_ok (c := .plain) (refs := []) hM 0 he
  obtain ⟨h1, h2⟩ := EnvOk.parts k (Ctx.inside_kept Γ rfl)
  exact ⟨env', e, .clos k.1 h1 h2 ⟨runs, .inl rfl, ps, r, rfl, l, h⟩ rfl⟩

theorem const_ok {Γ ρ c e t} (h : HasType D hexRules Γ ρ c e t) (k : e.isConst) {θ env M}
    (hM : ValsOk D S M C) (he : EnvOk D S C θ env Γ) :
    ∀ runs, c = .kept runs → ∃ v, evalConst M env e = some v ∧ ValOk D S runs v (t.subst θ) := by
  induction h with
  | @lit Γ ρ l =>
    intro runs ec; cases ec
    exact ⟨_, rfl, .lit (by cases l <;> simp [Lit.ty, Ty.subst])⟩
  | @var Γ ρ i s runs σ hi m ha =>
    intro runs ec; cases ec
    obtain ⟨v, _, k, _, hv⟩ := look_ok hM he hi
    refine ⟨v, hv (by simp [m]), ?_⟩
    rw [Ty.subst_subst]
    simp only [SlotOk, m] at k
    exact k _ fun a m => by rw [ha a m]; simp [Ty.subst]
  | varMut hi m =>
    intro runs ec; cases ec
    obtain ⟨_, _, _, hv, _⟩ := look_ok hM he hi
    exact hv m
  | fn l hr h _ =>
    intro runs ec; cases ec
    cases hr
    obtain ⟨env', e, k⟩ := closure_ok hM he l h
    exact ⟨_, by simp [evalConst, e], k⟩
  | forget _ ih =>
    intro runs ec; cases ec
    obtain ⟨v, e, k⟩ := ih k he _ rfl; exact ⟨v, e, k.forget⟩
  | @op Γ ρ o es t ts l _ ho ih =>
    intro runs ec; cases ec
    simp only [Expr.isConst, Bool.and_eq_true] at k
    have plain : ∀ t ∈ ts, t.1 = .plain := by
      intro t m
      cases ho with
      | call => simp [Op.isConst] at k
      | callHere => simp [Op.isConst] at k
      | sharedUpdate => simp [Op.isConst] at k
      | array h => rw [h t m]
      | _ => simp only [List.mem_map] at m; obtain ⟨_, _, rfl⟩ := m; rfl
    have key : ∀ (es : List Expr) (ts : List (Class × Ty)), allConst es → es.length = ts.length →
        (∀ t ∈ ts, t.1 = .plain) →
        (∀ (i : Nat) e c u, es[i]? = some e → ts[i]? = some (c, u) → e.isConst → c = .plain →
          ∃ v, evalConst M env e = some v ∧ ValOk D S [] v (u.subst θ)) →
        ∃ vs, evalConsts M env es = some vs ∧
          UsesOk D S C vs (ts.map fun t => (t.1, t.2.subst θ)) := by
      intro es
      induction es with
      | nil =>
        intro ts _ l _ _
        cases ts with
        | nil => exact ⟨[], rfl, All2.nil⟩
        | cons => simp at l
      | cons e es ihs =>
        intro ts c l p k
        cases ts with
        | nil => simp at l
        | cons u ts =>
          simp only [allConst, Bool.and_eq_true] at c
          have pu := p u (by simp)
          obtain ⟨v, hv, h1⟩ := k 0 e u.1 u.2 rfl rfl c.1 pu
          obtain ⟨vs, hvs, h2⟩ := ihs ts c.2 (by simpa using l) (fun t m => p t (by simp [m]))
            fun i e c u a b => k (i + 1) e c u (by simpa using a) (by simpa using b)
          refine ⟨v :: vs, by simp [evalConsts, hv, hvs], .cons ?_ h2⟩
          simp only [pu]; exact h1
    obtain ⟨vs, hvs, k'⟩ := key es ts k.2 l plain fun i e c u a b c' p =>
      ih i e c u a b c' he _ p
    obtain ⟨v, hb, hv⟩ := build_ok (ho.subst θ) k.1 k'
    exact ⟨v, by simp [evalConst, hvs, hb], hv⟩
  | fnHere => intro runs ec; cases ec
  | varHere => intro runs ec; cases ec
  | run => intro runs ec; cases ec
  | _ => simp [Expr.isConst] at k

theorem ChangeOk.subst {c t u} (h : ChangeOk c t u) (θ : Nat → Ty) :
    ChangeOk c (t.subst θ) (u.subst θ) := by
  cases h with
  | assign => exact .assign
  | push => simp only [Ty.subst, List.map_cons, List.map_nil]; exact .push
  | setAt => simp only [Ty.subst, List.map_cons, List.map_nil]; exact .setAt

/-- A variable keeps its type. -/
theorem ChangeOk.new_ok {c t u old v} (h : ChangeOk c t u) (ho : ValOk D S [] old t)
    (hv : ValOk D S [] v u) :
    ∃ r, c.new old v = some r ∧ ∀ w, r = some w → ValOk D S [] w t := by
  cases h with
  | assign => exact ⟨_, rfl, fun w e => by cases e; exact hv⟩
  | push =>
    obtain ⟨vs, rfl, k⟩ := ho.elems
    refine ⟨_, rfl, fun w e => ?_⟩
    cases e
    refine .array (fun x m => ?_) rfl
    simp only [List.mem_append, List.mem_singleton] at m
    rcases m with m | rfl
    · exact k x m
    · exact hv
  | setAt =>
    obtain ⟨vs, rfl, k⟩ := ho.elems
    obtain ⟨ws, rfl, hws⟩ := hv.fields
    obtain ⟨i, _, rfl, h1, ht⟩ := hws.cons_inv_right
    obtain ⟨x, _, rfl, h2, ht⟩ := ht.cons_inv_right
    cases ht.nil_right
    obtain ⟨i, rfl⟩ := h1.int
    simp only [Change.new]
    split
    · refine ⟨_, rfl, fun w e => ?_⟩
      cases e
      refine .array (fun y m => ?_) rfl
      rcases List.mem_or_eq_of_mem_set m with m | rfl
      · exact k y m
      · exact h2
    · exact ⟨_, rfl, fun w e => by cases e⟩

/-! ## One step -/

variable {T : Ty}

theorem fine {c K} {M : Mem} (hs : ValsOk D S M.shared S) (hm : ValsOk D S M.cells C)
    (h : CtrlOk D S C T c K) : Fine D T (.next ⟨c, K, M⟩) := ⟨S, C, hs, hm, h⟩

/-- Entering a body, with its arguments and what it took along. -/
theorem body_ok {Γ : Ctx} {runs n body u θ env args K c' ρ t} {ps : List Ty} {M : Mem}
    (hs : ValsOk D S M.shared S) (hm : ValsOk D S M.cells C) (he : EnvOk D S C θ env Γ)
    (h : FnOk D Γ runs n body u) (e : Ty.fn ps t = u.subst θ)
    (ha : UsesOk D S C args (takes runs ps)) (hK : StackOk D S T C K c' t ρ)
    (f : Fits .plain c') :
    args.length = n ∧ Fine D T (.next ⟨.eval (args ++ env) body, .call :: K, M⟩) := by
  obtain ⟨runs', hr, ps', r, rfl, l, hb⟩ := h
  simp only [Ty.subst, Ty.con.injEq, List.map_cons, List.cons.injEq, true_and] at e
  obtain ⟨rfl, rfl⟩ := e
  have ha' : UsesOk D S C args (takes runs' (ps'.map (Ty.subst θ))) := by
    rcases hr with rfl | rfl
    · exact ha
    · exact takes_plain (UsesOk.plain ha)
  refine ⟨by rw [ha'.1, takes_length]; simpa using l, ?_⟩
  refine fine hs hm (.eval (All2.append (params_ok ?_) he) hb .refl (.call hK f))
  rw [← takes_subst] at ha'
  exact All2.map_right.mp ha'

/-- Calling a function with values of its parameters' types. -/
theorem enter_ok {f runs args K c' ps t ρ} {M : Mem} (hs : ValsOk D S M.shared S)
    (hm : ValsOk D S M.cells C) (hf : ValOk D S runs f (.fn ps t))
    (ha : UsesOk D S C args (takes runs ps)) (hK : StackOk D S T C K c' t ρ)
    (k : Fits .plain c') : Fine D T (enter f args K M) := by
  generalize e : Ty.fn ps t = u at hf
  cases hf with
  | lit k => rename_i l; subst k; cases l <;> simp [Lit.ty] at e
  | tuple _ _ k => rw [k] at e; simp at e
  | array _ k => rw [k] at e; simp at e
  | ctor _ _ _ _ _ k => rw [k] at e; simp at e
  | loc _ k => rw [k] at e; simp at e
  | clos l h1 h2 b q =>
    obtain ⟨n, g⟩ := body_ok hs hm (EnvOk.of_parts l h1 h2) b (e.trans q) ha hK k
    simp only [enter, n, ite_true]; exact g
  | @recClos env defs i u _ _ runs' Γ ts θ l h1 h2 m b j q r =>
    obtain ⟨n, body, hd, w⟩ := recClos_body m b j
    have w : FnOk D (recs ts ++ Γ) runs n body u := by
      rcases r with rfl | rfl
      · exact w
      · exact w.forget
    have he : EnvOk D S C θ env Γ := EnvOk.of_parts l h1 h2
    have he : EnvOk D S C θ ((List.range defs.length).map (.recClos env defs) ++ env)
        (recs ts ++ Γ) := by
      refine EnvOk.generic he fun σ hσ => ?_
      rw [All2.map_left]
      refine ⟨by simpa using m, fun i x y hx hy => ?_⟩
      obtain ⟨_, rfl⟩ : i < defs.length ∧ i = x := by
        simpa [List.getElem?_eq_some_iff] using hx
      rw [AgreeOff.nil hσ]
      exact .recClos l h1 h2 m b hy rfl (.inl rfl)
    obtain ⟨n, g⟩ := body_ok hs hm he w (e.trans q) ha hK k
    simp only [enter, hd, n, ite_true]; exact g

/-- Running a closure that may only be run. -/
theorem enter_here {f args K c' ps t ρ} {M : Mem} (hs : ValsOk D S M.shared S)
    (hm : ValsOk D S M.cells C) (hf : HereOk D S C f (.fn ps t)) (ha : ValsOk D S args ps)
    (hK : StackOk D S T C K c' t ρ) (k : Fits .plain c') : Fine D T (enter f args K M) := by
  rcases hf.fn with hf | ⟨env, n, body, rfl, Γ, θ, ps', r, he, l, hb, rfl, rfl⟩
  · exact enter_ok hs hm hf (by simp only [takes]; exact All2.map_right.mpr ha) hK k
  · obtain ⟨n, g⟩ := body_ok (Γ := Γ) (runs := []) (ps := ps'.map (Ty.subst θ)) (t := r.subst θ)
      hs hm he ⟨[], .inl rfl, ps', r, rfl, l, hb⟩ (by simp [Ty.subst])
      (by simp only [takes]; exact All2.map_right.mpr ha) hK k
    simp only [enter, n, ite_true]; exact g

theorem apply_ok {o vs ts t K c' ρ} {M : Mem} (hs : ValsOk D S M.shared S)
    (hm : ValsOk D S M.cells C) (h : OpOk D o ts t) (hv : UsesOk D S C vs ts)
    (hK : StackOk D S T C K c' t ρ) (f : Fits .plain c') : Fine D T (o.apply vs K M) := by
  have ret : ∀ {v}, ValOk D S [] v t → Fine D T (.next ⟨.value v, K, M⟩) := fun k =>
    fine hs hm (.value (UseOk.fits (c := .plain) k f) hK)
  cases h with
  | call =>
    obtain ⟨g, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    exact enter_ok hs hm h1 ht hK f
  | callHere =>
    obtain ⟨g, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    exact enter_here hs hm h1 (UsesOk.plain ht) hK f
  | sharedUpdate =>
    obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
    obtain ⟨g, _, rfl, h2, ht⟩ := ht.cons_inv_right
    cases ht.nil_right
    obtain ⟨l, rfl, hl⟩ := ValOk.place h1
    obtain ⟨w, hw, k⟩ := All2.get_right hs hl
    simp only [Op.apply, hw]
    exact enter_here hs hm h2 (.cons k .nil) (.update hl hK f) .refl
  | tuple => have hv := hv.plain; exact ret (.tuple hv.1 hv.2 rfl)
  | array h =>
    obtain ⟨v, e, k⟩ := build_ok (.array h) rfl hv
    simp only [Op.build, Option.some.injEq] at e; subst e; exact ret k
  | ctor a b c =>
    obtain ⟨v, e, k⟩ := build_ok (.ctor a b c) rfl hv
    simp only [Op.build, Option.some.injEq] at e; subst e; exact ret k
  | prim h =>
    have hv := hv.plain
    cases h with
    | @sharedMake u =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      refine ⟨S ++ [u], C, (ValsOk.more hs [u]).append (.cons (h1.more [u]) .nil),
        ValsOk.more hm [u], .value (UseOk.fits (c := .plain) ?_ f) (hK.more [u])⟩
      exact .loc (by simp [hs.1]) rfl
    | sharedGet =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨l, rfl, hl⟩ := h1.place
      obtain ⟨w, hw, k⟩ := All2.get_right hs hl
      simp only [Op.apply, hw]
      exact ret k
    | neg =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨n, rfl⟩ := h1.int
      exact ret (.lit rfl)
    | not =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨b, rfl⟩ := h1.bool
      exact ret (.lit rfl)
    | panic =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨s, rfl⟩ := h1.string
      exact trivial
    | length =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      cases ht.nil_right
      obtain ⟨vs, rfl, _⟩ := h1.elems
      exact ret (.lit rfl)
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
        | some x => exact ret (hx x (List.mem_of_getElem? e))
    | div =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      obtain ⟨w, _, rfl, h2, ht⟩ := ht.cons_inv_right
      cases ht.nil_right
      obtain ⟨a, rfl⟩ := h1.int
      obtain ⟨b, rfl⟩ := h2.int
      simp only [Op.apply, Prim.pure]
      by_cases z : b = 0
      · simp only [z, ite_true]; trivial
      · simp only [z, ite_false]; exact ret (.lit rfl)
    | concat =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      obtain ⟨w, _, rfl, h2, ht⟩ := ht.cons_inv_right
      cases ht.nil_right
      obtain ⟨a, rfl⟩ := h1.string
      obtain ⟨b, rfl⟩ := h2.string
      exact ret (.lit rfl)
    | _ =>
      obtain ⟨v, _, rfl, h1, ht⟩ := hv.cons_inv_right
      obtain ⟨w, _, rfl, h2, ht⟩ := ht.cons_inv_right
      cases ht.nil_right
      obtain ⟨a, rfl⟩ := h1.int
      obtain ⟨b, rfl⟩ := h2.int
      exact ret (.lit rfl)

theorem go_ok {o done env rest K Γ ρ θ us t c'} {ts : List (Class × Ty)} {M : Mem}
    (hs : ValsOk D S M.shared S) (hm : ValsOk D S M.cells C)
    (he : EnvOk D S C θ env Γ) (hd : UsesOk D S C done us)
    (hr : All2 (fun e t => HasType D hexRules Γ ρ t.1 e t.2) rest ts)
    (ho : OpOk D o (us ++ ts.map fun t => (t.1, t.2.subst θ)) t)
    (hK : StackOk D S T C K c' t (ρ.map (Ty.subst θ))) (f : Fits .plain c') :
    Fine D T (o.go done env rest K M) := by
  cases rest with
  | nil =>
    cases hr.nil_left
    exact apply_ok hs hm (by simpa using ho) hd hK f
  | cons e es =>
    obtain ⟨u, ts, rfl, h1, ht⟩ := hr.cons_inv
    exact fine hs hm (.eval he h1 .refl (.args he hd ht ho hK f))

/-- The names a pattern binds, in scope. -/
theorem binds_ok {p v vs u θ env Γ} {bs : List Ty} (hv : ValOk D S [] v (u.subst θ))
    (hp : PatsOk D [p] [u] bs) (hm : p.matches v = some vs) (he : EnvOk D S C θ env Γ) :
    EnvOk D S C θ (vs ++ env) (bs.map Ty.mono ++ Γ) :=
  EnvOk.mono he (hp.binds θ [v] vs (.cons hv .nil) (by simp [matchesAll, hm]))

theorem pick_ok {v env K Γ ρ θ u t c'} {M : Mem} (hs : ValsOk D S M.shared S)
    (hm : ValsOk D S M.cells C) (hv : ValOk D S [] v (u.subst θ)) (he : EnvOk D S C θ env Γ)
    (hK : StackOk D S T C K c' (t.subst θ) (ρ.map (Ty.subst θ))) (f : Fits .plain c') :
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
    | none => exact pick_ok hs hm hv he hK f arms rest (later (.inl m))
    | some vs =>
      have inner := binds_ok hv hp m he
      cases g with
      | none => exact fine hs hm (.eval inner hb f hK)
      | some g =>
        refine fine hs hm (.eval (t := .bool) inner (hg g rfl) .refl ?_)
        simpa [Ty.subst] using
          StackOk.guard hv inner hb he rest (later (.inr (by simp))) hK f

theorem hit_of_covers {v u θ} {arms : List (Pat × Option Expr × Expr)}
    (h : Covers D ((arms.filter (·.2.1.isNone)).map fun a => [a.1]) [u])
    (hv : ValOk D S [] v (u.subst θ)) : Hit v arms := by
  obtain ⟨row, hr, m⟩ := h.sound θ [v] (.cons hv .nil)
  simp only [List.mem_map, List.mem_filter] at hr
  obtain ⟨⟨p, g, b⟩, ⟨ha, hg⟩, rfl⟩ := hr
  cases g with
  | none => exact ⟨p, b, ha, (matches_cons.mp m).1⟩
  | some => simp at hg

theorem matches_of_covers {p v u θ} (h : Covers D [[p]] [u]) (hv : ValOk D S [] v (u.subst θ)) :
    ∃ vs, p.matches v = some vs := by
  obtain ⟨row, hr, m⟩ := h.sound θ [v] (.cons hv .nil)
  simp only [List.mem_singleton] at hr; subst hr
  exact Option.isSome_iff_exists.mp (matches_cons.mp m).1

theorem bool_subst {θ : Nat → Ty} : Ty.bool.subst θ = .bool := by simp [Ty.subst]
theorem unit_subst {θ : Nat → Ty} : Ty.unit.subst θ = .unit := by simp [Ty.subst]

/-- A `let` whose value is only built: the value has every type that the names
may be used at. -/
theorem const_generic {Γ : Ctx} {ρ runs e u θ env vs} {M : List Val} (hM : ValsOk D S M C)
    (h : HasType D hexRules Γ ρ (.kept runs) e u) (c : e.isConst)
    (hR : hexRules.generic Γ vs e) (he : EnvOk D S C θ env Γ) :
    ∃ v, evalConst M env e = some v ∧
      ∀ σ, AgreeOff vs σ θ → ValOk D S runs v (u.subst σ) := by
  obtain ⟨v, hv, k⟩ := const_ok h c hM he _ rfl
  refine ⟨v, hv, fun σ hσ => ?_⟩
  rcases hR with rfl | ⟨_, free⟩
  · rw [AgreeOff.nil hσ]; exact k
  · obtain ⟨v', hv', k'⟩ := const_ok h c hM (EnvOk.agree he free hσ) _ rfl
    rw [hv] at hv'; cases hv'; exact k'

/-- The state an expression starts in is not stuck. -/
theorem eval_ok {env Γ ρ θ c c' e t K} {M : Mem} (hs : ValsOk D S M.shared S)
    (hm : ValsOk D S M.cells C) (ht : HasType D hexRules Γ ρ c e t) (he : EnvOk D S C θ env Γ)
    (f : Fits c c') (hK : StackOk D S T C K c' (t.subst θ) (ρ.map (Ty.subst θ))) :
    Fine D T (step ⟨.eval env e, K, M⟩) := by
  induction ht with
  | @lit _ _ l =>
    exact fine hs hm (.value (UseOk.fits (c := .plain) (ValOk.lit (by
      cases l <;> simp [Lit.ty, Ty.subst])) f) hK)
  | var hi m ha =>
    obtain ⟨v, hv, k⟩ := const_ok (.var (ρ := ρ) hi m ha) rfl hm he _ rfl
    simp only [evalConst] at hv
    simp only [step, hv]
    exact fine hs hm (.value (UseOk.fits (c := .kept _) k f) hK)
  | varMut hi m =>
    obtain ⟨v, hv, k⟩ := const_ok (.varMut (ρ := ρ) hi m) rfl hm he _ rfl
    simp only [evalConst] at hv
    simp only [step, hv]
    exact fine hs hm (.value (UseOk.fits (c := .plain) k f) hK)
  | varHere hi m =>
    obtain ⟨v, _, k, _, hv⟩ := look_ok hm he hi
    simp only [SlotOk, m] at k
    simp only [step, hv (by simp [m])]
    exact fine hs hm (.value (UseOk.fits (c := .here) k.2 f) hK)
  | fn l hr h _ =>
    cases hr
    obtain ⟨env', e, k⟩ := closure_ok hm he l h
    simp only [step, e]
    exact fine hs hm (.value (UseOk.fits (c := .kept _) k f) hK)
  | @fnHere Γ ρ n refs body ps r l h _ =>
    obtain ⟨env', e, k⟩ := capture_ok (c := .here) (refs := refs) hm 0 he
    simp only [step, e]
    exact fine hs hm (.value (UseOk.fits (c := .here)
      (HereOk.of_env k ⟨ps, r, rfl, l, h⟩ rfl) f) hK)
  | run _ ih => exact ih he (Fits.trans .run f) hK
  | forget _ ih => exact ih he (Fits.trans .forget f) hK
  | op l h ho =>
    exact go_ok hs hm he All2.nil ⟨l, fun i e t a b => h i e t.1 t.2 a b⟩
      (by simpa using ho.subst θ) hK f
  | ite hc ha hb =>
    exact fine hs hm (.eval he hc .refl (by rw [bool_subst]; exact StackOk.ite he ha hb hK f))
  | @switch _ _ _ _ _ _ bss hv hp hg hb hcov =>
    refine fine hs hm (.eval he hv .refl (.switch he ?_ hcov hK f))
    intro p g b m
    obtain ⟨i, hi⟩ := List.getElem?_of_mem m
    exact ⟨bss i, hp i p g b hi, fun g' e => hg i p g' b (e ▸ hi), hb i p g b hi⟩
  | @letIn _ _ p e rest u vs _ bs hv hp hcov hR hb =>
    simp only [step]
    split
    · rename_i c
      obtain ⟨v, hev, k⟩ := const_generic hm hv c hR he
      obtain ⟨xs, m⟩ := matches_of_covers hcov (k θ fun _ _ => rfl)
      simp only [hev, bindTo, m]
      refine fine hs hm (.eval ?_ hb f hK)
      have := EnvOk.generic (vs := xs) (xs := vs) (ts := bs.map (([] : List Bool), ·)) he
        fun σ hσ => All2.map_right.mpr (All2.map_right.mp
          (hp.binds σ [v] xs (.cons (k σ hσ) .nil) (by simp [matchesAll, m])))
      simpa [Function.comp_def] using this
    · rename_i c
      rcases hR with rfl | ⟨c', _⟩
      · exact fine hs hm (.eval he hv .refl (.letIn he hp hcov hb hK f))
      · exact absurd c' c
  | @letFn _ _ n refs body rest runs u vs _ hv hR hb =>
    obtain ⟨v, hev, k⟩ := const_generic hm hv rfl hR he
    simp only [step, Expr.isConst, ite_true, hev, bindTo, Pat.matches]
    refine fine hs hm (.eval ?_ hb f hK)
    exact EnvOk.generic (vs := [v]) (xs := vs) (ts := [(runs, u)]) he
      fun σ hσ => .cons (k σ hσ) .nil
  | @letRec Γ _ defs rest vs _ ts l h free hb =>
    obtain ⟨saved, e, k⟩ := capture_ok (c := .plain) (refs := []) hm 0 he
    simp only [step, e]
    refine fine hs hm (.eval (EnvOk.generic he fun σ hσ => ?_) hb f hK)
    obtain ⟨saved', e', k⟩ := capture_ok (c := .plain) (refs := []) hm 0 (EnvOk.agree he free hσ)
    rw [e] at e'; cases e'
    obtain ⟨h1, h2⟩ := EnvOk.parts k (Ctx.inside_kept Γ rfl)
    rw [All2.map_left]
    refine ⟨by simpa using l, fun i x y hx hy => ?_⟩
    obtain ⟨_, rfl⟩ : i < defs.length ∧ i = x := by
      simpa [List.getElem?_eq_some_iff] using hx
    exact .recClos k.1 h1 h2 l (fun i n b runs u hd ht => recs_body (h i n b runs u hd ht)) hy
      rfl (.inl rfl)
  | letMut h hb => exact fine hs hm (.eval he h .refl (.letMut he hb hK f))
  | change hi m hc h =>
    obtain ⟨v, hv, k, _⟩ := look_ok hm he hi
    simp only [SlotOk, m] at k
    obtain ⟨_, l, rfl, hl⟩ := k
    simp only [step, hv]
    rw [unit_subst] at hK
    exact fine hs hm (.eval he h .refl (.change hl (hc.subst θ) hK f))
  | «while» hc hb =>
    rw [unit_subst] at hK
    exact fine hs hm (.eval he hc .refl (by rw [bool_subst]; exact .whileCond he hc hb hK f))
  | ret h => exact fine hs hm (.eval he h .refl (.ret hK))

theorem take_cells {vs : List Val} {u} (h : ValsOk D S vs (C ++ [u])) :
    ValsOk D S (vs.take C.length) C := by
  obtain ⟨l, r, rfl, hl, _⟩ := All2.split h
  rw [← hl.1]; simpa using hl

/-- Progress and preservation: from a state that fits together a step is
never stuck, and what it leads to fits together. -/
theorem step_ok {s} (h : StateOk D T s) : Fine D T (step s) := by
  obtain ⟨c, K, M⟩ := s
  obtain ⟨S, C, hs, hm, hc⟩ := h
  simp only at hs hm hc
  cases hc with
  | eval he ht f hK => exact eval_ok hs hm ht he f hK
  | value hv hK =>
    cases hK with
    | nil => exact ⟨S, hv⟩
    | args he hd hr ho hK f =>
      exact go_ok hs hm he (hd.append (.cons hv .nil)) hr (by simpa using ho) hK f
    | ite he ha hb hK f =>
      obtain ⟨b, rfl⟩ := ValOk.bool hv
      cases b
      · exact fine hs hm (.eval he hb f hK)
      · exact fine hs hm (.eval he ha f hK)
    | switch he ha hc hK f => exact pick_ok hs hm hv he hK f _ ha (hit_of_covers hc hv)
    | guard hw hi hb he ha hit hK f =>
      obtain ⟨b, rfl⟩ := ValOk.bool hv
      cases b
      · exact pick_ok hs hm hw he hK f _ ha hit
      · exact fine hs hm (.eval hi hb f hK)
    | letIn he hp hc hb hK f =>
      obtain ⟨vs, m⟩ := matches_of_covers hc hv
      simp only [step, bindTo, m]
      exact fine hs hm (.eval (binds_ok hv hp m he) hb f hK)
    | @letMut _ env rest K Γ ρ θ u t c' he hb hK f =>
      refine ⟨S, C ++ [u.subst θ], hs, hm.append (.cons hv .nil), .eval (θ := θ) (.cons ?_ ?_) hb .refl ?_⟩
      · exact ⟨rfl, _, rfl, by simp [hm.1]⟩
      · have := EnvOk.more he [] [u.subst θ]
        rw [List.append_nil] at this; exact this
      · rw [hm.1]; exact .scope hK f
    | scope hK f =>
      exact ⟨S, _, hs, take_cells hm, .value (UseOk.fits (c := .plain) hv f) hK⟩
    | change hl hc hK f =>
      obtain ⟨old, ho, k⟩ := All2.get_right hm hl
      obtain ⟨r, e, k⟩ := hc.new_ok k hv
      simp only [step, ho, e]
      cases r with
      | none => trivial
      | some w =>
        exact ⟨S, C, hs, All2.set hm hl (k w rfl),
          .value (UseOk.fits (c := .plain) (ValOk.lit rfl) f) hK⟩
    | whileCond he hc hb hK f =>
      obtain ⟨b, rfl⟩ := ValOk.bool hv
      cases b
      · exact fine hs hm (.value (UseOk.fits (c := .plain) (ValOk.lit rfl) f) hK)
      · exact fine hs hm (.eval he hb .refl (.whileBody he hc hb hK f))
    | whileBody he hc hb hK f =>
      exact fine hs hm (.eval he hc .refl (by rw [bool_subst]; exact .whileCond he hc hb hK f))
    | call hK f => exact fine hs hm (.value (UseOk.fits (c := .plain) hv f) hK)
    | ret hK => exact fine hs hm (.returning hv hK)
    | update h hK f =>
      obtain ⟨w, hw, _⟩ := All2.get_right hs h
      simp only [step, (List.getElem?_eq_some_iff.mp hw).1, ite_true]
      exact ⟨S, C, All2.set hs h hv, hm, .value (UseOk.fits (c := .plain) hv f) hK⟩
  | returning hv hK =>
    generalize e : some _ = ρ at hK
    cases hK with
    | nil => simp at e
    | call hK f => cases e; exact fine hs hm (.value (UseOk.fits (c := .plain) hv f) hK)
    | ret hK => cases e; exact fine hs hm (.returning hv hK)
    | update _ hK => cases e; exact fine hs hm (.returning hv hK)
    | change _ _ hK => cases e; exact fine hs hm (.returning hv hK)
    | scope hK => cases e; exact ⟨S, _, hs, take_cells hm, .returning hv hK⟩
    | args _ _ _ _ hK | ite _ _ _ hK | switch _ _ _ hK | guard _ _ _ _ _ _ hK
    | letIn _ _ _ _ hK | letMut _ _ hK | whileCond _ _ _ hK | whileBody _ _ _ hK =>
      rw [← e] at hK; exact fine hs hm (.returning hv hK)

/-! ## The theorems -/

theorem init_ok {e t} (h : HasType D hexRules [] none .plain e t) : StateOk D t (init e) :=
  ⟨[], [], All2.nil, All2.nil,
    .eval (θ := Ty.var) EnvOk.nil h .refl (by rw [Ty.subst_var]; exact .nil)⟩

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
theorem soundness {e t s} (h : HasType D hexRules [] none .plain e t) (st : Steps (init e) s) :
    (∃ v S, step s = .done v ∧ ValOk D S [] v t) ∨ step s = .panicked ∨
      ∃ s', step s = .next s' := by
  have := step_ok (steps_ok (init_ok h) st)
  cases e : step s with
  | next s' => exact .inr (.inr ⟨s', rfl⟩)
  | done v => rw [e] at this; obtain ⟨S, k⟩ := this; exact .inl ⟨v, S, rfl, k⟩
  | panicked => exact .inr (.inl rfl)
  | stuck => rw [e] at this; exact this.elim

end HexCore
