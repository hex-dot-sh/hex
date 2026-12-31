import HexCore.Typing

/-!
# Values that have a type

`ValOk D S runs v t`: the value `v` is one of type `t` that may be used for
anything, and if it is a function it only runs its parameters `runs`. `S` says
the type of each `Shared` value. `HereOk D S C v t`: `v` is a function of type
`t` that may be run while the variables `C` are alive.

That the first says nothing of variables is the point: what a program may
keep never refers to a variable that can be gone.
-/

namespace HexCore

/-- The body of a function follows the rules, where `Γ` is what it has taken
along, and what is known of its parameters holds. -/
def BodyOk (D : Decls) (Γ : Ctx) (runs : List Bool) (n : Nat) (body : Expr) (u : Ty) : Prop :=
  ∃ ps r, u = .fn ps r ∧ ps.length = n ∧
    HasType D hexRules (params runs ps ++ Γ) (some r) .plain body r

/-- The same, where `runs` may leave out that a parameter is only run. -/
def FnOk (D : Decls) (Γ : Ctx) (runs : List Bool) (n : Nat) (body : Expr) (u : Ty) : Prop :=
  ∃ runs', (runs = runs' ∨ runs = []) ∧ BodyOk D Γ runs' n body u

theorem FnOk.forget {D Γ runs n body u} (h : FnOk D Γ runs n body u) : FnOk D Γ [] n body u :=
  let ⟨r, _, b⟩ := h; ⟨r, .inr rfl, b⟩

/-- Functions that know each other, with one type each. -/
abbrev recs (ts : List (List Bool × Ty)) : Ctx := ts.map fun t => ⟨[], t.2, .val t.1⟩

inductive ValOk (D : Decls) (S : List Ty) : List Bool → Val → Ty → Prop
  | lit {l t} : t = l.ty → ValOk D S [] (.lit l) t
  | tuple {vs ts t} : vs.length = ts.length →
      (∀ (i : Nat) v u, vs[i]? = some v → ts[i]? = some u → ValOk D S [] v u) →
      t = .tuple ts → ValOk D S [] (.tuple vs) t
  | array {vs u t} : (∀ v, v ∈ vs → ValOk D S [] v u) → t = .array u →
      ValOk D S [] (.array vs) t
  | ctor {n k d pl as vs t} : D n = some d → d.ctors[k]? = some pl → as.length = d.params →
      vs.length = pl.length →
      (∀ (i : Nat) v u, vs[i]? = some v → pl[i]? = some u →
        ValOk D S [] v (u.subst (Ty.inst as))) →
      t = .named n as → ValOk D S [] (.ctor n k vs) t
  | loc {l u t} : S[l]? = some u → t = .shared u → ValOk D S [] (.loc l) t
  /-- `θ` says what the variables of the code stand for in this value. The
  value of a generic name has all the types the name may be used at. No name
  it has is a variable, or one that may only be run. -/
  | clos {env n body u t runs} {Γ : Ctx} {θ : Nat → Ty} : env.length = Γ.length →
      (∀ (i : Nat) v s, env[i]? = some v → Γ[i]? = some s →
        (∃ runs, s.mode = .val runs) ∨ s.mode = .hidden ∧ ∀ l, v ≠ .cell l) →
      (∀ (i : Nat) v s runs σ, env[i]? = some v → Γ[i]? = some s → s.mode = .val runs →
        AgreeOff s.vars σ θ → ValOk D S runs v (s.ty.subst σ)) →
      FnOk D Γ runs n body u → t = u.subst θ → ValOk D S runs (.clos env n body) t
  | recClos {env defs i u t runs runs'} {Γ : Ctx} {ts : List (List Bool × Ty)} {θ : Nat → Ty} :
      env.length = Γ.length →
      (∀ (i : Nat) v s, env[i]? = some v → Γ[i]? = some s →
        (∃ runs, s.mode = .val runs) ∨ s.mode = .hidden ∧ ∀ l, v ≠ .cell l) →
      (∀ (i : Nat) v s runs σ, env[i]? = some v → Γ[i]? = some s → s.mode = .val runs →
        AgreeOff s.vars σ θ → ValOk D S runs v (s.ty.subst σ)) →
      defs.length = ts.length →
      (∀ (i : Nat) n b runs u, defs[i]? = some (n, b) → ts[i]? = some (runs, u) →
        FnOk D (recs ts ++ Γ) runs n b u) →
      ts[i]? = some (runs', u) → t = u.subst θ → (runs = runs' ∨ runs = []) →
      ValOk D S runs (.recClos env defs i) t

inductive HereOk (D : Decls) (S C : List Ty) : Val → Ty → Prop
  | kept {v t} : ValOk D S [] v t → HereOk D S C v t
  | clos {env n body u t} {Γ : Ctx} {θ : Nat → Ty} : env.length = Γ.length →
      (∀ (i : Nat) v s runs σ, env[i]? = some v → Γ[i]? = some s → s.mode = .val runs →
        AgreeOff s.vars σ θ → ValOk D S runs v (s.ty.subst σ)) →
      (∀ (i : Nat) v s, env[i]? = some v → Γ[i]? = some s → s.mode = .mutable →
        s.vars = [] ∧ ∃ l, v = .cell l ∧ C[l]? = some (s.ty.subst θ)) →
      (∀ (i : Nat) v s, env[i]? = some v → Γ[i]? = some s → s.mode = .here →
        s.vars = [] ∧ ∀ l, v ≠ .cell l) →
      (∀ (i : Nat) v s, env[i]? = some v → Γ[i]? = some s → s.mode = .here →
        HereOk D S C v (s.ty.subst θ)) →
      (∀ (i : Nat) v s, env[i]? = some v → Γ[i]? = some s → s.mode = .hidden →
        ∀ l, v ≠ .cell l) →
      BodyOk D Γ [] n body u → t = u.subst θ → HereOk D S C (.clos env n body) t

abbrev ValsOk (D : Decls) (S : List Ty) : List Val → List Ty → Prop := All2 (ValOk D S [])

/-- The value may be used as `c` says. -/
def UseOk (D : Decls) (S C : List Ty) : Class → Val → Ty → Prop
  | .kept runs, v, t => ValOk D S runs v t
  | .here, v, t => HereOk D S C v t

/-- What stands for a name in scope is right for it: its value; the place of a
variable that is alive; something to run; or nothing that will be used. -/
def SlotOk (D : Decls) (S C : List Ty) (θ : Nat → Ty) (v : Val) (s : Scheme) : Prop :=
  match s.mode with
  | .val runs => ∀ σ, AgreeOff s.vars σ θ → ValOk D S runs v (s.ty.subst σ)
  | .mutable => s.vars = [] ∧ ∃ l, v = .cell l ∧ C[l]? = some (s.ty.subst θ)
  | .here => s.vars = [] ∧ HereOk D S C v (s.ty.subst θ)
  | .hidden => ∀ l, v ≠ .cell l

/-- The names in scope. -/
def EnvOk (D : Decls) (S C : List Ty) (θ : Nat → Ty) : Env → Ctx → Prop := All2 (SlotOk D S C θ)

variable {D : Decls} {S C : List Ty}

theorem ValOk.no_cell {runs v t} (h : ValOk D S runs v t) (l : Nat) : v ≠ .cell l := by
  intro e; subst e; cases h

theorem HereOk.no_cell {v t} (h : HereOk D S C v t) (l : Nat) : v ≠ .cell l := by
  intro e; subst e; cases h with
  | kept h => exact h.no_cell l rfl

theorem ValOk.forget {runs v t} (h : ValOk D S runs v t) : ValOk D S [] v t := by
  cases h with
  | clos a b c d e => exact .clos a b c d.forget e
  | recClos a b c d e f g _ => exact .recClos a b c d e f g (.inr rfl)
  | lit h => exact .lit h
  | tuple a b c => exact .tuple a b c
  | array a b => exact .array a b
  | ctor a b c d e f => exact .ctor a b c d e f
  | loc a b => exact .loc a b

/-! ## Names in scope, in and out of closures -/

theorem HereOk.of_env {env n body u t} {Γ : Ctx} {θ : Nat → Ty} (h : EnvOk D S C θ env Γ)
    (b : BodyOk D Γ [] n body u) (e : t = u.subst θ) : HereOk D S C (.clos env n body) t := by
  refine .clos h.1 ?_ ?_ ?_ ?_ ?_ b e
  · intro i v s runs σ hv hs m a
    have := h.2 i v s hv hs; simp only [SlotOk, m] at this; exact this σ a
  · intro i v s hv hs m
    have := h.2 i v s hv hs; simp only [SlotOk, m] at this; exact this
  · intro i v s hv hs m
    have := h.2 i v s hv hs; simp only [SlotOk, m] at this; exact ⟨this.1, this.2.no_cell⟩
  · intro i v s hv hs m
    have := h.2 i v s hv hs; simp only [SlotOk, m] at this; exact this.2
  · intro i v s hv hs m
    have := h.2 i v s hv hs; simp only [SlotOk, m] at this; exact this

/-- What a function that is only run has around it. -/
theorem HereOk.fn {v ps t} (h : HereOk D S C v (.fn ps t)) :
    ValOk D S [] v (.fn ps t) ∨ ∃ env n body, v = .clos env n body ∧
      ∃ (Γ : Ctx) (θ : Nat → Ty) (ps' : List Ty) (r : Ty), EnvOk D S C θ env Γ ∧ ps'.length = n ∧
        HasType D hexRules (ps'.map Ty.mono ++ Γ) (some r) .plain body r ∧
        ps = ps'.map (Ty.subst θ) ∧ t = r.subst θ := by
  generalize e : Ty.fn ps t = u at h
  cases h with
  | kept h => exact .inl (e ▸ h)
  | @clos env n body _ _ Γ θ l a b c d f g k =>
    obtain ⟨ps', r, rfl, hn, hb⟩ := g
    rw [k] at e; simp only [Ty.subst, Ty.con.injEq, List.map_cons, List.cons.injEq, true_and] at e
    refine .inr ⟨env, n, body, rfl, Γ, θ, ps', r, ⟨l, fun i v s hv hs => ?_⟩, hn, hb, e.2, e.1⟩
    unfold SlotOk
    split <;> rename_i m
    · exact fun σ h => a i v s _ σ hv hs m h
    · exact b i v s hv hs m
    · exact ⟨(c i v s hv hs m).1, d i v s hv hs m⟩
    · exact f i v s hv hs m

/-- No name is a variable or one that may only be run. -/
def Ctx.Kept (Γ : Ctx) : Prop := ∀ s ∈ Γ, (∃ runs, s.mode = .val runs) ∨ s.mode = .hidden

theorem EnvOk.parts {env} {Γ : Ctx} {θ : Nat → Ty} (h : EnvOk D S C θ env Γ) (k : Γ.Kept) :
    (∀ (i : Nat) v s, env[i]? = some v → Γ[i]? = some s →
      (∃ runs, s.mode = .val runs) ∨ s.mode = .hidden ∧ ∀ l, v ≠ .cell l) ∧
    (∀ (i : Nat) v s runs σ, env[i]? = some v → Γ[i]? = some s → s.mode = .val runs →
      AgreeOff s.vars σ θ → ValOk D S runs v (s.ty.subst σ)) := by
  constructor
  · intro i v s hv hs
    have := h.2 i v s hv hs
    rcases k s (List.mem_of_getElem? hs) with m | m
    · exact .inl m
    · simp only [SlotOk, m] at this; exact .inr ⟨m, this⟩
  · intro i v s runs σ hv hs m a
    have := h.2 i v s hv hs; simp only [SlotOk, m] at this; exact this σ a

theorem EnvOk.of_parts {env} {Γ : Ctx} {θ : Nat → Ty} (l : env.length = Γ.length)
    (h1 : ∀ (i : Nat) v s, env[i]? = some v → Γ[i]? = some s →
      (∃ runs, s.mode = .val runs) ∨ s.mode = .hidden ∧ ∀ l, v ≠ .cell l)
    (h2 : ∀ (i : Nat) v s runs σ, env[i]? = some v → Γ[i]? = some s → s.mode = .val runs →
      AgreeOff s.vars σ θ → ValOk D S runs v (s.ty.subst σ)) : EnvOk D S C θ env Γ := by
  refine ⟨l, fun i v s hv hs => ?_⟩
  rcases h1 i v s hv hs with ⟨runs, m⟩ | ⟨m, k⟩
  · simp only [SlotOk, m]; exact fun σ a => h2 i v s runs σ hv hs m a
  · simp only [SlotOk, m]; exact k

theorem Ctx.inside_kept {refs i} : ∀ (Γ : Ctx), refs = [] → (Γ.inside .plain refs i).Kept
  | [], _ => by simp [Ctx.Kept, Ctx.inside]
  | s :: Γ, e => by
    intro s' m
    simp only [Ctx.inside, List.mem_cons] at m
    rcases m with rfl | m
    · subst e; cases h : s.mode <;> simp [Mode.inside]
    · exact Ctx.inside_kept Γ e s' m

/-- What a closure takes along is right for the names it sees. -/
theorem capture_ok {θ M c refs} (hM : ValsOk D S M C) : ∀ {env} {Γ : Ctx} (i : Nat),
    EnvOk D S C θ env Γ →
    ∃ env', capture M refs i env = some env' ∧ EnvOk D S C θ env' (Γ.inside c refs i)
  | [], Γ, i, h => by cases h.nil_left; exact ⟨[], rfl, All2.nil⟩
  | v :: env, Γ, i, h => by
    obtain ⟨s, Γ, rfl, h1, ht⟩ := h.cons_inv
    obtain ⟨env', he, ht⟩ := capture_ok (c := c) (refs := refs) hM (i + 1) ht
    have same : (∀ l, v ≠ .cell l) → takeAlong M refs i v = some v := by
      intro n; cases v <;> first | rfl | exact absurd rfl (n _)
    simp only [Ctx.inside]
    cases m : s.mode with
    | val runs =>
      simp only [SlotOk, m] at h1
      refine ⟨v :: env', ?_, .cons ?_ ht⟩
      · simp [capture, same (h1 θ fun _ _ => rfl).no_cell, he]
      · simpa only [SlotOk, Mode.inside] using h1
    | mutable =>
      simp only [SlotOk, m] at h1
      obtain ⟨e, l, rfl, hl⟩ := h1
      obtain ⟨w, hw, k⟩ := All2.get_right hM hl
      cases r : refs.contains i with
      | true =>
        refine ⟨.cell l :: env', by simp only [capture, takeAlong, he, r, ite_true, Option.bind_some, Option.map_some], .cons ?_ ht⟩
        simp only [SlotOk, Mode.inside, ite_true]; exact ⟨e, l, rfl, hl⟩
      | false =>
        refine ⟨w :: env', by
          simp only [capture, takeAlong, he, r, hw, Bool.false_eq_true, ite_false, Option.bind_some,
            Option.map_some], .cons ?_ ht⟩
        simp only [SlotOk, Mode.inside, Bool.false_eq_true, ite_false]
        intro σ a; rw [e] at a
        rw [show σ = θ from funext fun x => a x (by simp)]; exact k
    | here =>
      simp only [SlotOk, m] at h1
      refine ⟨v :: env', ?_, .cons ?_ ht⟩
      · simp [capture, same h1.2.no_cell, he]
      · by_cases x : c = .here
        · simp only [SlotOk, Mode.inside, x, ite_true]; exact h1
        · simp only [SlotOk, Mode.inside, x, ite_false]; exact h1.2.no_cell
    | hidden =>
      simp only [SlotOk, m] at h1
      exact ⟨v :: env', by simp [capture, same h1, he], .cons (by simpa only [SlotOk, Mode.inside]) ht⟩

theorem look_ok {θ M env i s} {Γ : Ctx} (hM : ValsOk D S M C) (h : EnvOk D S C θ env Γ)
    (e : Γ[i]? = some s) :
    ∃ v, env[i]? = some v ∧ SlotOk D S C θ v s ∧
      (s.mode = .mutable → ∃ w, look M env i = some w ∧ ValOk D S [] w (s.ty.subst θ)) ∧
      (s.mode ≠ .mutable → look M env i = some v) := by
  obtain ⟨v, hv, k⟩ := h.get_right e
  refine ⟨v, hv, k, fun m => ?_, fun m => ?_⟩
  · simp only [SlotOk, m] at k
    obtain ⟨_, l, rfl, hl⟩ := k
    obtain ⟨w, hw, k⟩ := All2.get_right hM hl
    exact ⟨w, by simp [look, hv, hw], k⟩
  · have n : ∀ l, v ≠ .cell l := by
      cases m' : s.mode with
      | val => simp only [SlotOk, m'] at k; exact (k θ fun _ _ => rfl).no_cell
      | mutable => exact absurd m' m
      | here => simp only [SlotOk, m'] at k; exact k.2.no_cell
      | hidden => simp only [SlotOk, m'] at k; exact k
    unfold look; rw [hv]
    cases v <;> first | rfl | exact absurd rfl (n _)

theorem Ctx.inside_append {c refs} : ∀ (Γ Γ' : Ctx) (i : Nat),
    Ctx.inside c refs i (Γ ++ Γ') = Ctx.inside c refs i Γ ++ Ctx.inside c refs (i + Γ.length) Γ'
  | [], Γ', i => by simp [Ctx.inside]
  | s :: Γ, Γ', i => by
    simp only [List.cons_append, Ctx.inside, List.length_cons]
    rw [Ctx.inside_append Γ Γ' (i + 1), Nat.add_right_comm, Nat.add_assoc]

theorem Ctx.inside_none {c} : ∀ (Γ : Ctx) (i j : Nat), Ctx.inside c [] i Γ = Ctx.inside c [] j Γ
  | [], _, _ => rfl
  | s :: Γ, i, j => by simp only [Ctx.inside, Ctx.inside_none Γ (i + 1) (j + 1)]; simp

theorem Ctx.inside_recs {c} : ∀ (ts : List (List Bool × Ty)) (i : Nat),
    Ctx.inside c [] i (recs ts) = recs ts
  | [], _ => rfl
  | t :: ts, i => by
    have := Ctx.inside_recs (c := c) ts (i + 1)
    simp only [recs] at this
    simp [recs, Ctx.inside, Mode.inside, this]

/-- The functions of a `let rec`, where they are defined. -/
theorem recs_body {Γ : Ctx} {ts : List (List Bool × Ty)} {n b runs u ρ}
    (h : HasType D hexRules (recs ts ++ Γ) ρ (.kept runs) (.fn n [] b) u) :
    FnOk D (recs ts ++ Γ.inside .plain [] 0) runs n b u := by
  generalize eg : recs ts ++ Γ = Γ' at h
  generalize ec : Class.kept runs = c at h
  generalize ee : Expr.fn n [] b = e at h
  induction h generalizing runs with
  | fn l _ hb =>
    cases ec; cases ee; subst eg
    rw [Ctx.inside_append, Ctx.inside_recs, Ctx.inside_none Γ _ 0] at hb
    exact ⟨_, .inl rfl, _, _, rfl, l, hb⟩
  | forget _ ih => cases ec; obtain ⟨r, _, h⟩ := ih eg rfl ee; exact ⟨r, .inr rfl, h⟩
  | _ => first | (cases ee; done) | (cases ec; done)

/-! ## The memory only grows, for what is alive -/

theorem ValOk.more {runs v t} (h : ValOk D S runs v t) (S') : ValOk D (S ++ S') runs v t := by
  induction h with
  | lit e => exact .lit e
  | tuple l _ e ih => exact .tuple l ih e
  | array _ e ih => exact .array ih e
  | ctor a b c l _ e ih => exact .ctor a b c l ih e
  | loc h e =>
    refine .loc ?_ e
    rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp h).1]; exact h
  | clos l k _ h e ih => exact .clos l k ih h e
  | recClos l k _ m h i e f ih => exact .recClos l k ih m h i e f

theorem HereOk.more {v t} (h : HereOk D S C v t) (S' C') : HereOk D (S ++ S') (C ++ C') v t := by
  induction h with
  | kept h => exact .kept (h.more S')
  | clos l a b c _ d e f ih =>
    refine .clos l (fun i v s runs σ hv hs m g => (a i v s runs σ hv hs m g).more S') ?_ c ih d e f
    intro i v s hv hs m
    obtain ⟨x, l, y, z⟩ := b i v s hv hs m
    exact ⟨x, l, y, by rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp z).1]; exact z⟩

theorem UseOk.more {c v t} (h : UseOk D S C c v t) (S' C') : UseOk D (S ++ S') (C ++ C') c v t := by
  cases c with
  | kept => exact ValOk.more h S'
  | here => exact HereOk.more h S' C'

theorem ValsOk.more {vs ts} (h : ValsOk D S vs ts) (S') : ValsOk D (S ++ S') vs ts :=
  h.mono fun _ _ k => k.more S'

theorem EnvOk.more {θ env Γ} (h : EnvOk D S C θ env Γ) (S' C') :
    EnvOk D (S ++ S') (C ++ C') θ env Γ := by
  refine h.mono fun v s k => ?_
  unfold SlotOk at k ⊢
  split <;> simp only [*] at k
  · exact fun σ a => (k σ a).more S'
  · obtain ⟨x, l, y, z⟩ := k
    exact ⟨x, l, y, by rw [List.getElem?_append_left (List.getElem?_eq_some_iff.mp z).1]; exact z⟩
  · exact ⟨k.1, k.2.more S' C'⟩
  · exact k

/-! ## New names -/

theorem EnvOk.nil {θ} : EnvOk D S C θ [] [] := All2.nil

/-- Names generic in `xs` come into scope: their values have every type the
names may be used at. -/
theorem EnvOk.generic {θ env Γ vs xs} {ts : List (List Bool × Ty)} (h : EnvOk D S C θ env Γ)
    (k : ∀ σ, AgreeOff xs σ θ → All2 (fun v t => ValOk D S t.1 v (t.2.subst σ)) vs ts) :
    EnvOk D S C θ (vs ++ env) (ts.map (fun t => ⟨xs, t.2, .val t.1⟩) ++ Γ) := by
  refine All2.append ?_ h
  rw [All2.map_right]
  refine ⟨(k θ fun _ _ => rfl).1, fun i v b hv hb σ hσ => ?_⟩
  exact (k σ hσ).2 i v _ hv hb

theorem AgreeOff.nil {σ θ} (h : AgreeOff [] σ θ) : σ = θ := funext fun a => h a (by simp)

/-- Names with one type come into scope. -/
theorem EnvOk.mono {θ env Γ vs} {bs : List Ty} (h : EnvOk D S C θ env Γ)
    (k : ValsOk D S vs (bs.map (Ty.subst θ))) :
    EnvOk D S C θ (vs ++ env) (bs.map Ty.mono ++ Γ) := by
  refine All2.append ?_ h
  rw [All2.map_right]
  refine (All2.map_right.mp k).mono fun v t h σ hσ => ?_
  rw [AgreeOff.nil hσ]; exact h

/-- The arguments of a function that runs the parameters `runs`. -/
theorem params_ok {θ} : ∀ {runs vs ps},
    All2 (fun v (t : Class × Ty) => UseOk D S C t.1 v (t.2.subst θ)) vs (takes runs ps) →
    All2 (SlotOk D S C θ) vs (params runs ps)
  | [], vs, ps, h => by
    simp only [takes, params] at h ⊢
    rw [All2.map_right] at h ⊢
    exact h.mono fun v t k σ hσ => by rw [AgreeOff.nil hσ]; exact k
  | _ :: _, vs, [], h => by simp only [takes, params] at h ⊢; cases h.nil_right; exact All2.nil
  | b :: bs, vs, p :: ps, h => by
    simp only [takes, params] at h ⊢
    obtain ⟨v, vs, rfl, h1, ht⟩ := h.cons_inv_right
    refine .cons ?_ (params_ok ht)
    cases b with
    | true => exact ⟨rfl, h1⟩
    | false => intro σ hσ; rw [AgreeOff.nil hσ]; exact h1

theorem takes_length : ∀ {runs ps}, (takes runs ps).length = ps.length
  | [], ps => by simp [takes]
  | _ :: _, [] => rfl
  | _ :: bs, _ :: ps => by simp [takes, takes_length (runs := bs)]

/-- A function that would only run a closure also takes a value to keep. -/
theorem takes_plain : ∀ {runs vs} {ps : List Ty}, ValsOk D S vs ps →
    All2 (fun v (t : Class × Ty) => UseOk D S C t.1 v t.2) vs (takes runs ps)
  | [], vs, ps, h => by simp only [takes]; rw [All2.map_right]; exact h
  | _ :: _, vs, [], h => by cases h.nil_right; exact All2.nil
  | b :: bs, vs, p :: ps, h => by
    obtain ⟨v, vs, rfl, h1, ht⟩ := h.cons_inv_right
    refine .cons ?_ (takes_plain ht)
    cases b with
    | true => exact .kept h1
    | false => exact h1

/-- Variables that no name around has may stand for anything: the heart of
why the rule for `let` is right. -/
theorem EnvOk.agree {θ σ env Γ xs} (h : EnvOk D S C θ env Γ)
    (free : ∀ a ∈ xs, ∀ s ∈ Γ, ¬ s.Free a) (hσ : AgreeOff xs σ θ) : EnvOk D S C σ env Γ := by
  refine ⟨h.1, fun i v s hv hs => ?_⟩
  have k := h.2 i v s hv hs
  have same : s.vars = [] → s.ty.subst θ = s.ty.subst σ := fun e =>
    Ty.subst_congr _ fun a ha => by
      by_cases m : a ∈ xs
      · exact absurd ⟨by simp [e], ha⟩ (free a m s (List.mem_of_getElem? hs))
      · exact (hσ a m).symm
  unfold SlotOk at k ⊢
  split <;> simp only [*] at k
  · intro τ hτ
    have := k (fun a => if a ∈ s.vars then τ a else θ a) fun a ha => by simp [ha]
    rw [Ty.subst_congr (θ := τ)] at this
    · exact this
    · intro a ha
      by_cases m : a ∈ s.vars
      · simp [m]
      · have : a ∉ xs := fun x => free a x s (List.mem_of_getElem? hs) ⟨m, ha⟩
        simp [m, hτ a m, hσ a this]
  · obtain ⟨e, l, y, z⟩ := k; exact ⟨e, l, y, same e ▸ z⟩
  · exact ⟨k.1, same k.1 ▸ k.2⟩
  · exact k

/-! ## What a value of a type is -/

/-- What a value of the type `con c as` can be. -/
def Shape (D : Decls) (S : List Ty) (c : TyCon) (as : List Ty) (v : Val) : Prop :=
    match c, v with
    | .unit, .lit .unit => True
    | .int, .lit (.int _) => True
    | .bool, .lit (.bool _) => True
    | .string, .lit (.string _) => True
    | .tuple, .tuple vs => ValsOk D S vs as
    | .array, .array vs => ∃ u, as = [u] ∧ ∀ v ∈ vs, ValOk D S [] v u
    | .shared, .loc l => ∃ u, as = [u] ∧ S[l]? = some u
    | .named n, .ctor n' k vs => n' = n ∧ ∃ d pl, D n = some d ∧ d.ctors[k]? = some pl ∧
        as.length = d.params ∧ ValsOk D S vs (pl.map (Ty.subst (Ty.inst as)))
    | .fn, .clos .. | .fn, .recClos .. => True
    | _, _ => False

theorem recClos_body {Γ : Ctx} {ts : List (List Bool × Ty)} {defs : List (Nat × Expr)}
    {i : Nat} {runs u}
    (l : defs.length = ts.length)
    (h : ∀ (i : Nat) n b runs u, defs[i]? = some (n, b) → ts[i]? = some (runs, u) →
      FnOk D Γ runs n b u) (k : ts[i]? = some (runs, u)) :
    ∃ n b, defs[i]? = some (n, b) ∧ FnOk D Γ runs n b u := by
  obtain ⟨⟨n, b⟩, hd, _⟩ := All2.get_right (P := fun _ _ => True) ⟨l, by simp⟩ k
  exact ⟨n, b, hd, h _ _ _ _ _ hd k⟩

theorem ValOk.shape {runs v c as} (h : ValOk D S runs v (.con c as)) : Shape D S c as v := by
  generalize e : Ty.con c as = t at h
  cases h with
  | @lit l _ k => subst k; cases l <;> simp [Lit.ty] at e <;> obtain ⟨rfl, _⟩ := e <;> trivial
  | tuple l k f => rw [f] at e; cases e; exact ⟨l, k⟩
  | array k f => rw [f] at e; cases e; exact ⟨_, rfl, k⟩
  | ctor a b c l k f =>
    rw [f] at e; cases e
    exact ⟨rfl, _, _, a, b, c, All2.map_right.mpr ⟨l, k⟩⟩
  | loc k f => rw [f] at e; cases e; exact ⟨_, rfl, k⟩
  | clos _ _ _ h f =>
    obtain ⟨_, _, ps, r, rfl, _⟩ := h
    rw [f] at e; simp [Ty.subst] at e; obtain ⟨rfl, _⟩ := e; trivial
  | recClos _ _ _ l h k f _ =>
    obtain ⟨n, b, _, _, _, ps, r, rfl, _⟩ := recClos_body l h k
    rw [f] at e; simp [Ty.subst] at e; obtain ⟨rfl, _⟩ := e; trivial

section
variable {runs : List Bool}

theorem ValOk.int {v} (h : ValOk D S runs v .int) : ∃ n, v = .lit (.int n) := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  rename_i l _; cases l <;> first | exact h.elim | exact ⟨_, rfl⟩

theorem ValOk.bool {v} (h : ValOk D S runs v .bool) : ∃ b, v = .lit (.bool b) := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  rename_i l _; cases l <;> first | exact h.elim | exact ⟨_, rfl⟩

theorem ValOk.string {v} (h : ValOk D S runs v .string) : ∃ s, v = .lit (.string s) := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  rename_i l _; cases l <;> first | exact h.elim | exact ⟨_, rfl⟩

theorem ValOk.elems {v u} (h : ValOk D S runs v (.array u)) :
    ∃ vs, v = .array vs ∧ ∀ v ∈ vs, ValOk D S [] v u := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  obtain ⟨_, e, h⟩ := h; cases e; exact ⟨_, rfl, h⟩

theorem ValOk.fields {v us} (h : ValOk D S runs v (.tuple us)) :
    ∃ vs, v = .tuple vs ∧ ValsOk D S vs us := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  exact ⟨_, rfl, h⟩

theorem ValOk.place {v u} (h : ValOk D S runs v (.shared u)) :
    ∃ l, v = .loc l ∧ S[l]? = some u := by
  have h := h.shape
  cases v <;> simp only [Shape] at h
  obtain ⟨_, e, h⟩ := h; cases e; exact ⟨_, rfl, h⟩
end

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
