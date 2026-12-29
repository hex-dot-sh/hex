import HexCore.Syntax

/-!
# How a program runs

A machine with a stack of frames and a store. `step` is a function, so
programs can be run in Lean (`Examples.lean`). `Outcome.stuck` is what the
proof is about: an operation given a value it is not for, a name with no
value, a `switch` no arm of which matches.
-/

namespace HexCore

/-- What is still to be done with the value being computed. -/
inductive Frame where
  /-- The values so far of `op`, and the expressions still to compute. -/
  | args (o : Op) (done : List Val) (env : Env) (rest : List Expr)
  | ite (env : Env) (a b : Expr)
  | switch (env : Env) (arms : List (Pat × Option Expr × Expr))
  /-- The guard of an arm: the body to go on with, or the arms left for `v`. -/
  | guard (v : Val) (inner : Env) (body : Expr) (env : Env)
      (arms : List (Pat × Option Expr × Expr))
  | letIn (env : Env) (p : Pat) (rest : Expr)
  /-- The end of a function's body: where `return` goes. -/
  | call
  | ret
  /-- `Shared.update` waits for the new value. -/
  | update (l : Nat)
  deriving Repr

inductive Ctrl where
  | eval (env : Env) (e : Expr)
  | value (v : Val)
  /-- `return v` on its way out of the nearest function. -/
  | returning (v : Val)
  deriving Repr

structure State where
  ctrl : Ctrl
  stack : List Frame
  store : List Val
  deriving Repr

inductive Outcome where
  | next (s : State)
  | done (v : Val)
  | panicked
  | stuck
  deriving Repr

/-- Enters the function `f`. -/
def enter (f : Val) (args : List Val) (K : List Frame) (M : List Val) : Outcome :=
  match f with
  | .clos env n body =>
    if args.length = n then .next ⟨.eval (args ++ env) body, .call :: K, M⟩ else .stuck
  | .recClos env defs i =>
    match defs[i]? with
    | some (n, body) =>
      if args.length = n then
        .next ⟨.eval (args ++ ((List.range defs.length).map (.recClos env defs) ++ env)) body,
          .call :: K, M⟩
      else .stuck
    | none => .stuck
  | _ => .stuck

/-- The primitive functions that only compute: a value or a panic. -/
def Prim.pure : Prim → List Val → Option (Option Val)
  | .neg, [.lit (.int n)] => some (some (.lit (.int (-n))))
  | .not, [.lit (.bool b)] => some (some (.lit (.bool !b)))
  | .add, [.lit (.int a), .lit (.int b)] => some (some (.lit (.int (a + b))))
  | .sub, [.lit (.int a), .lit (.int b)] => some (some (.lit (.int (a - b))))
  | .mul, [.lit (.int a), .lit (.int b)] => some (some (.lit (.int (a * b))))
  | .div, [.lit (.int a), .lit (.int b)] =>
    if b = 0 then some none else some (some (.lit (.int (a.tdiv b))))
  | .lt, [.lit (.int a), .lit (.int b)] => some (some (.lit (.bool (a < b))))
  | .eq, [.lit (.int a), .lit (.int b)] => some (some (.lit (.bool (a = b))))
  | .concat, [.lit (.string a), .lit (.string b)] => some (some (.lit (.string (a ++ b))))
  | .length, [.array vs] => some (some (.lit (.int vs.length)))
  | .unsafeGet, [.array vs, .lit (.int i)] =>
    if i < 0 then some none else some vs[i.toNat]?
  | .panic, [.lit (.string _)] => some none
  | _, _ => none

/-- Does `o` with the values `vs`. -/
def Op.apply (o : Op) (vs : List Val) (K : List Frame) (M : List Val) : Outcome :=
  match o, vs with
  | .call, f :: args => enter f args K M
  | .tuple, vs => .next ⟨.value (.tuple vs), K, M⟩
  | .array, vs => .next ⟨.value (.array vs), K, M⟩
  | .ctor t k, vs => .next ⟨.value (.ctor t k vs), K, M⟩
  | .prim .sharedMake, [v] => .next ⟨.value (.loc M.length), K, M ++ [v]⟩
  | .prim .sharedGet, [.loc l] =>
    match M[l]? with
    | some v => .next ⟨.value v, K, M⟩
    | none => .stuck
  | .prim .sharedUpdate, [.loc l, f] =>
    match M[l]? with
    | some v => enter f [v] (.update l :: K) M
    | none => .stuck
  | .prim p, vs =>
    match p.pure vs with
    | some (some v) => .next ⟨.value v, K, M⟩
    | some none => .panicked
    | none => .stuck
  | .call, [] => .stuck

/-- Goes on with the expressions of `o`, or does it when none is left. -/
def Op.go (o : Op) (done : List Val) (env : Env) (rest : List Expr) (K : List Frame)
    (M : List Val) : Outcome :=
  match rest with
  | [] => o.apply done K M
  | e :: es => .next ⟨.eval env e, .args o done env es :: K, M⟩

/-- The first arm that matches `v`. -/
def pick (v : Val) (env : Env) (K : List Frame) (M : List Val) :
    List (Pat × Option Expr × Expr) → Outcome
  | [] => .stuck
  | (p, g, body) :: arms =>
    match p.matches v with
    | none => pick v env K M arms
    | some vs =>
      match g with
      | none => .next ⟨.eval (vs ++ env) body, K, M⟩
      | some g => .next ⟨.eval (vs ++ env) g, .guard v (vs ++ env) body env arms :: K, M⟩

/-- `let p = v; rest`. -/
def bindTo (p : Pat) (v : Val) (env : Env) (rest : Expr) (K : List Frame) (M : List Val) :
    Outcome :=
  match p.matches v with
  | some vs => .next ⟨.eval (vs ++ env) rest, K, M⟩
  | none => .stuck

def step : State → Outcome
  | ⟨.eval env e, K, M⟩ =>
    match e with
    | .lit l => .next ⟨.value (.lit l), K, M⟩
    | .var i =>
      match env[i]? with
      | some v => .next ⟨.value v, K, M⟩
      | none => .stuck
    | .fn n body => .next ⟨.value (.clos env n body), K, M⟩
    | .op o es => o.go [] env es K M
    | .ite c a b => .next ⟨.eval env c, .ite env a b :: K, M⟩
    | .switch e arms => .next ⟨.eval env e, .switch env arms :: K, M⟩
    | .letIn p e rest =>
      if e.isConst then
        match evalConst env e with
        | some v => bindTo p v env rest K M
        | none => .stuck
      else .next ⟨.eval env e, .letIn env p rest :: K, M⟩
    | .letRec defs rest =>
      .next ⟨.eval ((List.range defs.length).map (.recClos env defs) ++ env) rest, K, M⟩
    | .ret e => .next ⟨.eval env e, .ret :: K, M⟩
  | ⟨.value v, K, M⟩ =>
    match K with
    | [] => .done v
    | .args o done env rest :: K => o.go (done ++ [v]) env rest K M
    | .ite env a b :: K =>
      match v with
      | .lit (.bool true) => .next ⟨.eval env a, K, M⟩
      | .lit (.bool false) => .next ⟨.eval env b, K, M⟩
      | _ => .stuck
    | .switch env arms :: K => pick v env K M arms
    | .guard w inner body env arms :: K =>
      match v with
      | .lit (.bool true) => .next ⟨.eval inner body, K, M⟩
      | .lit (.bool false) => pick w env K M arms
      | _ => .stuck
    | .letIn env p rest :: K => bindTo p v env rest K M
    | .call :: K => .next ⟨.value v, K, M⟩
    | .ret :: K => .next ⟨.returning v, K, M⟩
    | .update l :: K => if l < M.length then .next ⟨.value v, K, M.set l v⟩ else .stuck
  | ⟨.returning v, K, M⟩ =>
    match K with
    | [] => .stuck
    | .call :: K => .next ⟨.value v, K, M⟩
    | _ :: K => .next ⟨.returning v, K, M⟩

/-- Any number of steps. -/
inductive Steps : State → State → Prop
  | refl {s} : Steps s s
  | cons {s t u} : step s = .next t → Steps t u → Steps s u

theorem Steps.trans {a b c} (h : Steps a b) (k : Steps b c) : Steps a c := by
  induction h with
  | refl => exact k
  | cons h _ ih => exact .cons h (ih k)

/-- A program at its start. -/
def init (e : Expr) : State := ⟨.eval [] e, [], []⟩

/-- What a program comes to in at most `n` steps; `next` when that was not
enough. -/
def run : Nat → State → Outcome
  | 0, s => .next s
  | n + 1, s =>
    match step s with
    | .next t => run n t
    | o => o

/-! ## Building a value touches nothing -/

theorem build_apply {o : Op} {vs v} (h : o.build vs = some v) (K M) :
    o.apply vs K M = .next ⟨.value v, K, M⟩ := by
  unfold Op.build at h
  split at h <;> cases h <;> simp [Op.apply, Prim.pure]

mutual
/-- What `let` computes at once is what the machine arrives at, with the
stack and the store as they were. -/
theorem evalConst_runs (env : Env) : ∀ (e : Expr) (v : Val), evalConst env e = some v →
    ∀ K M, Steps ⟨.eval env e, K, M⟩ ⟨.value v, K, M⟩
  | .lit l, v, h, K, M => by
    simp only [evalConst, Option.some.injEq] at h; subst h; exact .cons rfl .refl
  | .var i, v, h, K, M => by
    simp only [evalConst] at h; exact .cons (by simp [step, h]) .refl
  | .fn n b, v, h, K, M => by
    simp only [evalConst, Option.some.injEq] at h; subst h; exact .cons rfl .refl
  | .op o es, v, h, K, M => by
    simp only [evalConst, Option.bind_eq_some_iff] at h
    obtain ⟨vs, hvs, hb⟩ := h
    obtain ⟨t, h1, h2⟩ := evalConsts_runs env es vs hvs o [] v (by simpa using hb) K M
    exact .cons (by simpa [step] using h1) h2
  | .ite .., _, h, _, _ | .switch .., _, h, _, _ | .letIn .., _, h, _, _
  | .letRec .., _, h, _, _ | .ret .., _, h, _, _ => by simp [evalConst] at h
theorem evalConsts_runs (env : Env) : ∀ (es : List Expr) (vs : List Val),
    evalConsts env es = some vs → ∀ (o : Op) (done : List Val) (v : Val),
    o.build (done ++ vs) = some v → ∀ K M,
    ∃ t, o.go done env es K M = .next t ∧ Steps t ⟨.value v, K, M⟩
  | [], vs, h, o, done, v, hb, K, M => by
    simp only [evalConsts, Option.some.injEq] at h; subst h
    exact ⟨_, by simpa [Op.go] using build_apply hb K M, .refl⟩
  | e :: es, vs, h, o, done, v, hb, K, M => by
    simp only [evalConsts, Option.bind_eq_some_iff, Option.map_eq_some_iff] at h
    obtain ⟨w, hw, ws, hws, rfl⟩ := h
    obtain ⟨t, h1, h2⟩ := evalConsts_runs env es ws hws o (done ++ [w]) v (by simpa using hb) K M
    exact ⟨_, rfl, (evalConst_runs env e w hw _ M).trans (.cons (by simpa [step] using h1) h2)⟩
end

end HexCore
