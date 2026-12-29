import HexCore.Typing

/-!
# Values that have a type

`ValOk D S v t`: the value `v` is one of type `t`, where `S` says the type
of each place of the store. A function has a type when its body follows the
rules in names that its saved values fit.
-/

namespace HexCore

inductive ValOk (D : Decls) (S : List Ty) : Val → Ty → Prop
  | lit {l t} : t = l.ty → ValOk D S (.lit l) t
  | tuple {vs ts t} : vs.length = ts.length →
      (∀ (i : Nat) v u, vs[i]? = some v → ts[i]? = some u → ValOk D S v u) →
      t = .tuple ts → ValOk D S (.tuple vs) t
  | array {vs u t} : (∀ v, v ∈ vs → ValOk D S v u) → t = .array u → ValOk D S (.array vs) t
  | ctor {n k d pl as vs t} : D n = some d → d.ctors[k]? = some pl → as.length = d.params →
      vs.length = pl.length →
      (∀ (i : Nat) v u, vs[i]? = some v → pl[i]? = some u →
        ValOk D S v (u.subst (Ty.inst as))) →
      t = .named n as → ValOk D S (.ctor n k vs) t
  | loc {l u t} : S[l]? = some u → t = .shared u → ValOk D S (.loc l) t
  /-- `θ` says what the variables of the code stand for in this value. The
  value of a generic name has all the types the name may be used at. -/
  | clos {env n body τ t} {Γ : Ctx} {θ : Nat → Ty} : env.length = Γ.length →
      (∀ (i : Nat) v s σ, env[i]? = some v → Γ[i]? = some s → AgreeOff s.vars σ θ →
        ValOk D S v (s.ty.subst σ)) →
      HasType D letRule Γ none (.fn n body) τ → t = τ.subst θ → ValOk D S (.clos env n body) t
  | recClos {env defs i τ t} {Γ : Ctx} {ts : List Ty} {θ : Nat → Ty} : env.length = Γ.length →
      (∀ (i : Nat) v s σ, env[i]? = some v → Γ[i]? = some s → AgreeOff s.vars σ θ →
        ValOk D S v (s.ty.subst σ)) →
      defs.length = ts.length →
      (∀ (i : Nat) n b u, defs[i]? = some (n, b) → ts[i]? = some u →
        HasType D letRule (ts.map Ty.mono ++ Γ) none (.fn n b) u) →
      ts[i]? = some τ → t = τ.subst θ → ValOk D S (.recClos env defs i) t

abbrev ValsOk (D : Decls) (S : List Ty) : List Val → List Ty → Prop := All2 (ValOk D S)

/-- The names in scope have values of their types. -/
def EnvOk (D : Decls) (S : List Ty) (θ : Nat → Ty) : Env → Ctx → Prop :=
  All2 fun v s => ∀ σ, AgreeOff s.vars σ θ → ValOk D S v (s.ty.subst σ)

variable {D : Decls} {S : List Ty}

theorem EnvOk.get {θ env Γ} (h : EnvOk D S θ env Γ) (i : Nat) (v s σ) (hv : env[i]? = some v)
    (hs : Γ[i]? = some s) (a : AgreeOff s.vars σ θ) : ValOk D S v (s.ty.subst σ) :=
  h.2 i v s hv hs σ a

theorem EnvOk.of {θ env} {Γ : Ctx} (l : env.length = Γ.length)
    (h : ∀ (i : Nat) v s σ, env[i]? = some v → Γ[i]? = some s → AgreeOff s.vars σ θ →
      ValOk D S v (s.ty.subst σ)) : EnvOk D S θ env Γ :=
  ⟨l, fun i v s hv hs σ a => h i v s σ hv hs a⟩

/-- The functions of a `let rec`, once their types are known. -/
theorem EnvOk.recs {θ env defs Γ} {ts : List Ty} (he : EnvOk D S θ env Γ)
    (l : defs.length = ts.length)
    (h : ∀ (i : Nat) n b u, defs[i]? = some (n, b) → ts[i]? = some u →
      HasType D letRule (ts.map Ty.mono ++ Γ) none (.fn n b) u) :
    ValsOk D S ((List.range defs.length).map (.recClos env defs)) (ts.map (Ty.subst θ)) := by
  unfold ValsOk
  rw [All2.map_right, All2.map_left]
  refine ⟨by simpa using l, fun i x y hx hy => ?_⟩
  obtain ⟨_, rfl⟩ : i < defs.length ∧ i = x := by
    simpa [List.getElem?_eq_some_iff] using hx
  exact .recClos he.1 (EnvOk.get he) l h hy rfl

/-! ## The store only grows -/

theorem ValOk.more {v t} (h : ValOk D S v t) (S') : ValOk D (S ++ S') v t := by
  induction h with
  | lit e => exact .lit e
  | tuple l _ e ih => exact .tuple l ih e
  | array _ e ih => exact .array ih e
  | ctor a b c l _ e ih => exact .ctor a b c l ih e
  | loc h e =>
    refine .loc ?_ e
    rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp h).1]; exact h
  | clos l _ h e ih => exact .clos l ih h e
  | recClos l _ m h k e ih => exact .recClos l ih m h k e

theorem ValsOk.more {vs ts} (h : ValsOk D S vs ts) (S') : ValsOk D (S ++ S') vs ts :=
  h.mono fun _ _ k => k.more S'

theorem EnvOk.more {θ env Γ} (h : EnvOk D S θ env Γ) (S') : EnvOk D (S ++ S') θ env Γ :=
  h.mono fun _ _ k σ a => (k σ a).more S'

/-! ## Names in scope -/

theorem EnvOk.nil {θ} : EnvOk D S θ [] [] := All2.nil

/-- Names generic in `xs` come into scope: their values have every type the
names may be used at. -/
theorem EnvOk.generic {θ env Γ vs xs} {bs : List Ty} (h : EnvOk D S θ env Γ)
    (k : ∀ σ, AgreeOff xs σ θ → ValsOk D S vs (bs.map (Ty.subst σ))) :
    EnvOk D S θ (vs ++ env) (bs.map (Scheme.mk xs) ++ Γ) := by
  refine All2.append ?_ h
  rw [All2.map_right]
  refine ⟨by simpa using (k θ fun _ _ => rfl).1, fun i v b hv hb σ hσ => ?_⟩
  exact (k σ hσ).2 i v _ hv (by simp [hb])

theorem AgreeOff.nil {σ θ} (h : AgreeOff [] σ θ) : σ = θ := funext fun a => h a (by simp)

/-- Names with one type come into scope. -/
theorem EnvOk.mono {θ env Γ vs} {bs : List Ty} (h : EnvOk D S θ env Γ)
    (k : ValsOk D S vs (bs.map (Ty.subst θ))) :
    EnvOk D S θ (vs ++ env) (bs.map Ty.mono ++ Γ) :=
  EnvOk.generic h fun σ hσ => by rw [hσ.nil]; exact k

/-- Variables that no name around has may stand for anything: the heart of
why the rule for `let` is right. -/
theorem EnvOk.agree {θ σ env Γ xs} (h : EnvOk D S θ env Γ)
    (free : ∀ a ∈ xs, ∀ s ∈ Γ, ¬ s.Free a) (hσ : AgreeOff xs σ θ) : EnvOk D S σ env Γ := by
  refine ⟨h.1, fun i v s hv hs τ hτ => ?_⟩
  have := h.2 i v s hv hs (fun a => if a ∈ s.vars then τ a else θ a) fun a ha => by simp [ha]
  rw [Ty.subst_congr (θ := τ)] at this
  · exact this
  · intro a ha
    by_cases m : a ∈ s.vars
    · simp [m]
    · have : a ∉ xs := fun x => free a x s (List.mem_of_getElem? hs) ⟨m, ha⟩
      simp [m, hτ a m, hσ a this]

/-! ## What a value of a type is -/

/-- The types of functions are function types. -/
theorem recClos_fn {Γ τ} {ts : List Ty} {defs : List (Nat × Expr)} {i : Nat} (l : defs.length = ts.length)
    (h : ∀ (i : Nat) n b u, defs[i]? = some (n, b) → ts[i]? = some u →
      HasType D letRule Γ none (.fn n b) u) (k : ts[i]? = some τ) :
    ∃ n b, defs[i]? = some (n, b) ∧ HasType D letRule Γ none (.fn n b) τ := by
  obtain ⟨⟨n, b⟩, hd, _⟩ := All2.get_right (P := fun _ _ => True) ⟨l, by simp⟩ k
  exact ⟨n, b, hd, h _ _ _ _ hd k⟩

/-- What a value of the type `con c as` can be. -/
def Shape (D : Decls) (S : List Ty) (c : TyCon) (as : List Ty) (v : Val) : Prop :=
    match c, v with
    | .unit, .lit .unit => True
    | .int, .lit (.int _) => True
    | .bool, .lit (.bool _) => True
    | .string, .lit (.string _) => True
    | .tuple, .tuple vs => ValsOk D S vs as
    | .array, .array vs => ∃ u, as = [u] ∧ ∀ v ∈ vs, ValOk D S v u
    | .shared, .loc l => ∃ u, as = [u] ∧ S[l]? = some u
    | .named n, .ctor n' k vs => n' = n ∧ ∃ d pl, D n = some d ∧ d.ctors[k]? = some pl ∧
        as.length = d.params ∧ ValsOk D S vs (pl.map (Ty.subst (Ty.inst as)))
    | .fn, .clos .. | .fn, .recClos .. => True
    | _, _ => False

theorem ValOk.shape {v c as} (h : ValOk D S v (.con c as)) : Shape D S c as v := by
  generalize e : Ty.con c as = t at h
  cases h with
  | @lit l _ k => subst k; cases l <;> simp [Lit.ty] at e <;> obtain ⟨rfl, _⟩ := e <;> trivial
  | tuple l k f => rw [f] at e; cases e; exact ⟨l, k⟩
  | array k f => rw [f] at e; cases e; exact ⟨_, rfl, k⟩
  | ctor a b c l k f =>
    rw [f] at e; cases e
    exact ⟨rfl, _, _, a, b, c, All2.map_right.mpr ⟨l, k⟩⟩
  | loc k f => rw [f] at e; cases e; exact ⟨_, rfl, k⟩
  | clos _ _ h f => cases h; rw [f] at e; simp [Ty.subst] at e; obtain ⟨rfl, _⟩ := e; trivial
  | recClos _ _ l h k f =>
    obtain ⟨n, b, _, h⟩ := recClos_fn l h k
    cases h; rw [f] at e; simp [Ty.subst] at e; obtain ⟨rfl, _⟩ := e; trivial

theorem ValOk.int {v} (h : ValOk D S v .int) : ∃ n, v = .lit (.int n) := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  rename_i l _; cases l <;> first | exact h.elim | exact ⟨_, rfl⟩

theorem ValOk.bool {v} (h : ValOk D S v .bool) : ∃ b, v = .lit (.bool b) := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  rename_i l _; cases l <;> first | exact h.elim | exact ⟨_, rfl⟩

theorem ValOk.string {v} (h : ValOk D S v .string) : ∃ s, v = .lit (.string s) := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  rename_i l _; cases l <;> first | exact h.elim | exact ⟨_, rfl⟩

theorem ValOk.elems {v u} (h : ValOk D S v (.array u)) :
    ∃ vs, v = .array vs ∧ ∀ v ∈ vs, ValOk D S v u := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  obtain ⟨_, e, h⟩ := h; cases e; exact ⟨_, rfl, h⟩

theorem ValOk.place {v u} (h : ValOk D S v (.shared u)) : ∃ l, v = .loc l ∧ S[l]? = some u := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  obtain ⟨_, e, h⟩ := h; cases e; exact ⟨_, rfl, h⟩

/-! ## Patterns -/

theorem matchesAll_append {ps qs : List Pat} {vs ws : List Val} (l : ps.length = vs.length) :
    matchesAll (ps ++ qs) (vs ++ ws) =
      (matchesAll ps vs).bind fun xs => (matchesAll qs ws).map (xs ++ ·) := by
  induction ps generalizing vs with
  | nil => cases vs with
    | nil => simp [matchesAll]
    | cons => simp at l
  | cons p ps ih => cases vs with
    | nil => simp at l
    | cons v vs =>
      simp only [List.cons_append, matchesAll]
      rw [ih (by simpa using l)]
      cases p.matches v <;> simp
      cases matchesAll ps vs <;> simp
      cases matchesAll qs ws <;> simp

/-- The values a pattern binds have the types of its names. -/
theorem PatsOk.binds {ps ts bs} (h : PatsOk D ps ts bs) (θ : Nat → Ty) :
    ∀ vs ws, ValsOk D S vs (ts.map (Ty.subst θ)) → matchesAll ps vs = some ws →
      ValsOk D S ws (bs.map (Ty.subst θ)) := by
  induction h with
  | nil =>
    intro vs ws hv hm
    cases hv.nil_right; simp [matchesAll] at hm; subst hm; exact All2.nil
  | wild _ ih =>
    intro vs ws hv hm
    obtain ⟨v, vs, rfl, _, ht⟩ := hv.cons_inv_right
    simp [matchesAll, Pat.matches] at hm
    exact ih _ _ ht hm
  | var _ ih =>
    intro vs ws hv hm
    obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    simp [matchesAll, Pat.matches] at hm
    obtain ⟨xs, hx, rfl⟩ := hm
    exact .cons h1 (ih _ _ ht hx)
  | @lit l ps ts bs _ ih =>
    intro vs ws hv hm
    obtain ⟨v, vs, rfl, _, ht⟩ := hv.cons_inv_right
    simp only [matchesAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hm
    obtain ⟨xs, hx, ys, hy, rfl⟩ := hm
    cases v <;> simp [Pat.matches] at hx
    obtain ⟨_, rfl⟩ := hx
    exact ih _ _ ht (by simpa using hy)
  | @tuple qs us ps ts bs l _ ih =>
    intro vs ws hv hm
    obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    simp only [matchesAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hm
    obtain ⟨xs, hx, ys, hy, rfl⟩ := hm
    simp only [Ty.subst] at h1
    cases v <;> simp only [Pat.matches, reduceCtorEq] at hx
    have h1 : ValsOk D S _ _ := h1.shape
    refine ih _ _ (by simpa using h1.append ht) ?_
    rw [matchesAll_append (by rw [l, h1.1]; simp)]
    simp [hx, hy]
  | @ctor t k d pl as qs ps ts bs hd hk ha l _ ih =>
    intro vs ws hv hm
    obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    simp only [matchesAll, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hm
    obtain ⟨xs, hx, ys, hy, rfl⟩ := hm
    simp only [Ty.subst] at h1
    cases v <;> simp only [Pat.matches, reduceCtorEq] at hx
    rename_i _ _ us
    split at hx
    · rename_i e; obtain ⟨rfl, rfl⟩ := e
      obtain ⟨_, d', pl', hd', hk', _, h1⟩ := h1.shape
      rw [hd] at hd'; cases hd'; rw [hk] at hk'; cases hk'
      refine ih (us ++ vs) _ ?_ ?_
      · rw [List.map_append, List.map_map]
        refine All2.append ?_ ht
        have : (Ty.subst θ ∘ Ty.subst (Ty.inst as)) = Ty.subst (Ty.inst (as.map (Ty.subst θ))) :=
          funext fun u => Ty.subst_inst θ as u
        rw [this]; exact h1
      · rw [matchesAll_append (by rw [l, h1.1]; simp)]
        simp [hx, hy]
    · cases hx
  | as _ ih =>
    intro vs ws hv hm
    obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    simp only [matchesAll, Pat.matches, Option.bind_eq_some_iff, Option.map_eq_some_iff] at hm
    obtain ⟨xs, ⟨zs, hz, rfl⟩, ys, hy, rfl⟩ := hm
    exact .cons h1 (ih _ _ (.cons h1 ht) (by simp [matchesAll, hz, hy]))
  | or _ _ ih1 ih2 =>
    intro vs ws hv hm
    obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    simp only [matchesAll, Pat.matches, Option.bind_eq_some_iff, Option.map_eq_some_iff,
      Option.or_eq_some_iff] at hm
    obtain ⟨xs, hx, ys, hy, rfl⟩ := hm
    rcases hx with hx | ⟨_, hx⟩
    · exact ih1 _ _ (.cons h1 ht) (by simp [matchesAll, hx, hy])
    · exact ih2 _ _ (.cons h1 ht) (by simp [matchesAll, hx, hy])

/-! ### No case is left out -/

def Matches (ps : List Pat) (vs : List Val) : Prop := (matchesAll ps vs).isSome

theorem matches_cons {p ps v vs} :
    Matches (p :: ps) (v :: vs) ↔ (p.matches v).isSome ∧ Matches ps vs := by
  simp only [Matches, matchesAll]
  cases p.matches v <;> simp

theorem matches_append {ps qs vs ws} (l : ps.length = vs.length) :
    Matches (ps ++ qs) (vs ++ ws) ↔ Matches ps vs ∧ Matches qs ws := by
  simp only [Matches, matchesAll_append l]
  cases matchesAll ps vs <;> simp

/-- The value with the head `h` and the parts `vs`. -/
def Head.with : Head → List Val → Val
  | .tuple, vs => .tuple vs
  | .ctor t k, vs => .ctor t k vs
  | .lit l, _ => .lit l

theorem parts_length {h : Head} {n : Nat} {p : Pat} : ∀ {qs}, qs ∈ p.parts h n → qs.length = n := by
  induction p using Pat.rec (motive_2 := fun _ => True) with
  | wild => intro qs hq; simp [Pat.parts] at hq; simp [hq]
  | var => intro qs hq; simp [Pat.parts] at hq; simp [hq]
  | lit l =>
    intro qs hq; simp only [Pat.parts] at hq; split at hq
    · rename_i e; simp at hq; simp [hq, e.2]
    · simp at hq
  | tuple ps =>
    intro qs hq; simp only [Pat.parts] at hq; split at hq
    · rename_i e; simp at hq; simp [hq, e.2]
    · simp at hq
  | ctor t k ps =>
    intro qs hq; simp only [Pat.parts] at hq; split at hq
    · rename_i e; simp at hq; simp [hq, e.2]
    · simp at hq
  | as p ih => exact ih
  | or p q ih1 ih2 => intro qs hq; exact (List.mem_append.mp hq).elim ih1 ih2
  | nil => trivial
  | cons => trivial

theorem parts_matches {h : Head} {vs : List Val} {p : Pat} : ∀ {qs},
    qs ∈ p.parts h vs.length → Matches qs vs → (p.matches (h.with vs)).isSome := by
  induction p using Pat.rec (motive_2 := fun _ => True) with
  | wild => intros; simp [Pat.matches]
  | var => intros; simp [Pat.matches]
  | lit l =>
    intro qs hq _
    simp only [Pat.parts] at hq; split at hq
    · rename_i e; rw [e.1]; simp [Head.with, Pat.matches]
    · simp at hq
  | tuple ps =>
    intro qs hq m
    simp only [Pat.parts] at hq; split at hq
    · rename_i e; rw [e.1]; simp at hq; subst hq; simpa [Head.with, Pat.matches, Matches] using m
    · simp at hq
  | ctor t k ps =>
    intro qs hq m
    simp only [Pat.parts] at hq; split at hq
    · rename_i e; rw [e.1]; simp at hq; subst hq; simpa [Head.with, Pat.matches, Matches] using m
    · simp at hq
  | as p ih => intro qs hq m; simpa [Pat.matches] using ih hq m
  | or p q ih1 ih2 =>
    intro qs hq m
    simp only [Pat.parts, List.mem_append] at hq
    simp only [Pat.matches, Option.isSome_or, Bool.or_eq_true]
    exact hq.imp (ih1 · m) (ih2 · m)
  | nil => trivial
  | cons => trivial

theorem always_matches {p : Pat} (v : Val) : p.always → (p.matches v).isSome := by
  induction p using Pat.rec (motive_2 := fun _ => True) with
  | wild => simp [Pat.matches]
  | var => simp [Pat.matches]
  | as p ih => simpa [Pat.always, Pat.matches] using ih
  | or p q ih1 ih2 =>
    simp only [Pat.always, Pat.matches, Bool.or_eq_true, Option.isSome_or]
    exact fun h => h.imp ih1 ih2
  | nil => trivial
  | cons => trivial
  | _ => simp [Pat.always]

theorem open_matches {h : Head} {rows : List (List Pat)} {us vs}
    (e : ∃ row ∈ open_ h us.length rows, Matches row (us ++ vs)) :
    ∃ row ∈ rows, Matches row (h.with us :: vs) := by
  obtain ⟨row, hr, m⟩ := e
  simp only [open_, List.mem_flatMap] at hr
  obtain ⟨r, hr, k⟩ := hr
  refine ⟨r, hr, ?_⟩
  cases r with
  | nil => simp at k
  | cons p ps =>
    simp only [List.mem_map] at k
    obtain ⟨qs, hq, rfl⟩ := k
    rw [matches_cons]
    have := (matches_append (parts_length hq)).mp m
    exact ⟨parts_matches hq this.1, this.2⟩

theorem Covers.sound {rows ts} (h : Covers D rows ts) (θ : Nat → Ty) :
    ∀ vs, ValsOk D S vs (ts.map (Ty.subst θ)) → ∃ row ∈ rows, Matches row vs := by
  induction h with
  | done h => intro vs hv; cases hv.nil_right; exact ⟨_, h, by simp [Matches, matchesAll]⟩
  | skip _ ih =>
    intro vs hv
    obtain ⟨v, vs, rfl, _, ht⟩ := hv.cons_inv_right
    obtain ⟨row, hr, m⟩ := ih _ ht
    simp only [HexCore.skip, List.mem_filterMap] at hr
    obtain ⟨r, hr, k⟩ := hr
    refine ⟨r, hr, ?_⟩
    cases r with
    | nil => simp at k
    | cons p ps =>
      simp only [Option.ite_none_right_eq_some, Option.some.injEq] at k
      obtain ⟨a, rfl⟩ := k
      exact matches_cons.mpr ⟨always_matches v a, m⟩
  | unit _ ih =>
    intro vs hv
    obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    simp only [Ty.subst, List.map_nil] at h1
    have h1 := h1.shape
    cases v <;> simp only [Shape] at h1
    rename_i l _; cases l <;> try exact h1.elim
    exact open_matches (h := .lit .unit) (us := []) (ih vs ht)
  | bool _ _ ih1 ih2 =>
    intro vs hv
    obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    simp only [Ty.subst, List.map_nil] at h1
    have h1 := h1.shape
    cases v <;> simp only [Shape] at h1
    rename_i l _; cases l <;> try exact h1.elim
    rename_i b _; cases b
    · exact open_matches (h := .lit (.bool false)) (us := []) (ih2 vs ht)
    · exact open_matches (h := .lit (.bool true)) (us := []) (ih1 vs ht)
  | tuple _ ih =>
    intro vs hv
    obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    simp only [Ty.subst] at h1
    have h1 := h1.shape
    cases v <;> simp only [Shape] at h1
    rename_i us _
    have l := h1.1; simp only [List.length_map] at l
    refine open_matches (h := .tuple) (us := us) ?_
    rw [l]; exact ih _ (by simpa using h1.append ht)
  | @ctors rows t d as ts hd _ ih =>
    intro vs hv
    obtain ⟨v, vs, rfl, h1, ht⟩ := hv.cons_inv_right
    simp only [Ty.subst] at h1
    have h1 := h1.shape
    cases v <;> simp only [Shape] at h1
    rename_i t' k us _
    obtain ⟨rfl, d', pl, hd', hk, _, h1⟩ := h1
    rw [hd] at hd'; cases hd'
    have l := h1.1; simp only [List.length_map] at l
    refine open_matches (h := .ctor t' k) (us := us) ?_
    rw [l]
    refine ih k pl hk _ ?_
    rw [List.map_append, List.map_map]
    refine All2.append ?_ ht
    have : (Ty.subst θ ∘ Ty.subst (Ty.inst as)) = Ty.subst (Ty.inst (as.map (Ty.subst θ))) :=
      funext fun u => Ty.subst_inst θ as u
    rw [this]; exact h1

end HexCore
