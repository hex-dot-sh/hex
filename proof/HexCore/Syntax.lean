import HexCore.Types

/-!
# Programs and values

Names are numbers (de Bruijn indices): 0 is the innermost name in scope.
Nothing in a program is annotated; the types are found by the rules in
`Typing.lean`.
-/

namespace HexCore

inductive Lit where
  | unit
  | int (n : Int)
  | bool (b : Bool)
  | string (s : String)
  deriving DecidableEq, Repr

def Lit.ty : Lit → Ty
  | .unit => .unit
  | .int _ => .int
  | .bool _ => .bool
  | .string _ => .string

/-- Patterns (reference, section 6). A pattern binds its names from left to
right; the first is index 0. -/
inductive Pat where
  | wild
  | var
  | lit (l : Lit)
  | tuple (ps : List Pat)
  /-- Constructor `k` of the declared type `t`. -/
  | ctor (t k : Nat) (ps : List Pat)
  /-- `p as x`: `x` first, then the names of `p`. -/
  | as (p : Pat)
  | or (p q : Pat)
  deriving Repr

/-- What a program can do with values it has. -/
inductive Prim where
  | neg | not
  | add | sub | mul
  /-- Panics when it divides by zero. -/
  | div
  | lt | eq
  | concat
  /-- `Array.length`. -/
  | length
  /-- `Array.unsafeGet`: panics outside the array. -/
  | unsafeGet
  /-- `Shared.make`, `Shared.get`, `Shared.update`. -/
  | sharedMake | sharedGet | sharedUpdate
  | panic
  deriving DecidableEq, Repr

/-- The forms that compute the expressions they hold, from left to right, and
then do one thing with the values. -/
inductive Op where
  /-- `f(a, b)`: the function comes first. -/
  | call
  | tuple
  | array
  /-- Constructor `k` of the declared type `t`. -/
  | ctor (t k : Nat)
  | prim (p : Prim)
  deriving DecidableEq, Repr

/-- What can be done to a variable, given the value of an expression. -/
inductive Change where
  /-- `x = e`. -/
  | assign
  /-- `x->Array.push(e)`. -/
  | push
  /-- `x[i] = v`, where `e` is `(i, v)`: panics outside the array. -/
  | setAt
  deriving DecidableEq, Repr

inductive Expr where
  | lit (l : Lit)
  | var (i : Nat)
  /-- `(x1, ..., xn) => body`; in the body `x1` is 0. `refs` are the
  variables from outside that the closure changes, by their numbers where it
  is written: those it shares, and of any other it keeps the value of the
  moment. Hex finds the list itself; here it is part of the program. -/
  | fn (n : Nat) (refs : List Nat) (body : Expr)
  | op (o : Op) (es : List Expr)
  | ite (c a b : Expr)
  /-- Each arm is a pattern, a guard and a body. -/
  | switch (e : Expr) (arms : List (Pat × Option Expr × Expr))
  /-- `let p = e; rest`. -/
  | letIn (p : Pat) (e rest : Expr)
  /-- `let rec f1 = ... and f2 = ...; rest`: each a number of parameters and
  a body. In the bodies and in `rest`, `f1` is 0 (after the parameters). -/
  | letRec (defs : List (Nat × Expr)) (rest : Expr)
  /-- `let mut x = e; rest`. -/
  | letMut (e rest : Expr)
  /-- Changes the variable `i` with the value of `e`. -/
  | change (i : Nat) (c : Change) (e : Expr)
  | while (c body : Expr)
  /-- `return e`. -/
  | ret (e : Expr)
  deriving Repr

inductive Val where
  | lit (l : Lit)
  | tuple (vs : List Val)
  | array (vs : List Val)
  | ctor (t k : Nat) (vs : List Val)
  /-- A function with the values of the names around it. -/
  | clos (env : List Val) (n : Nat) (body : Expr)
  /-- Function `i` of a `let rec`. -/
  | recClos (env : List Val) (defs : List (Nat × Expr)) (i : Nat)
  /-- A `Shared` value: its place in the store. -/
  | loc (l : Nat)
  /-- Not a value of a program: what stands in an environment for a `let mut`
  variable, the place of its value in the variables alive now. -/
  | cell (l : Nat)
  deriving Repr

/-- The values of the names in scope. -/
abbrev Env := List Val

/-- What a use of the name `i` gives, where `C` are the values of the `let
mut` variables that are alive. -/
def look (C : List Val) (env : Env) (i : Nat) : Option Val :=
  match env[i]? with
  | some (.cell l) => C[l]?
  | v => v

/-- What a closure that changes the variables `refs` takes along for the name
`i`, for which `v` stands: a variable of `refs` as a variable, any other as
the value it has now. -/
def takeAlong (C : List Val) (refs : List Nat) (i : Nat) : Val → Option Val
  | .cell l => if refs.contains i then some (.cell l) else C[l]?
  | v => some v

/-- What a closure takes along of its surroundings; `i` is the number of the
first name. -/
def capture (C : List Val) (refs : List Nat) (i : Nat) : Env → Option Env
  | [] => some []
  | v :: vs => (takeAlong C refs i v).bind fun w => (capture C refs (i + 1) vs).map (w :: ·)

/-! ## Values that are only built

`is_constant` of `recheck.rs`: what the value of a `let` must be for the name
to be generic (D21.8). `evalConst` gives the value; that it is the one the
machine arrives at, and that the machine touches nothing on the way, is
`evalConst_runs` in `Machine.lean`. -/

def Op.isConst : Op → Bool
  | .tuple | .array | .ctor _ _ | .prim .neg | .prim .not => true
  | _ => false

mutual
def Expr.isConst : Expr → Bool
  | .lit _ | .var _ | .fn _ _ _ => true
  | .op o es => o.isConst && allConst es
  | _ => false
def allConst : List Expr → Bool
  | [] => true
  | e :: es => e.isConst && allConst es
end

def Op.build : Op → List Val → Option Val
  | .tuple, vs => some (.tuple vs)
  | .array, vs => some (.array vs)
  | .ctor t k, vs => some (.ctor t k vs)
  | .prim .neg, [.lit (.int n)] => some (.lit (.int (-n)))
  | .prim .not, [.lit (.bool b)] => some (.lit (.bool !b))
  | _, _ => none

mutual
def evalConst (C : List Val) (env : Env) : Expr → Option Val
  | .lit l => some (.lit l)
  | .var i => look C env i
  | .fn n refs body => (capture C refs 0 env).map fun env => .clos env n body
  | .op o es => (evalConsts C env es).bind o.build
  | _ => none
def evalConsts (C : List Val) (env : Env) : List Expr → Option (List Val)
  | [] => some []
  | e :: es => (evalConst C env e).bind fun v => (evalConsts C env es).map (v :: ·)
end

/-! ## Matching -/

mutual
/-- The values of the names of `p` when it matches `v`. -/
def Pat.matches : Pat → Val → Option (List Val)
  | .wild, _ => some []
  | .var, v => some [v]
  | .lit l, .lit l' => if l = l' then some [] else none
  | .tuple ps, .tuple vs => matchesAll ps vs
  | .ctor t k ps, .ctor t' k' vs => if t = t' ∧ k = k' then matchesAll ps vs else none
  | .as p, v => (p.matches v).map (v :: ·)
  | .or p q, v => (p.matches v).or (q.matches v)
  | _, _ => none
def matchesAll : List Pat → List Val → Option (List Val)
  | [], [] => some []
  | p :: ps, v :: vs => (p.matches v).bind fun xs => (matchesAll ps vs).map (xs ++ ·)
  | _, _ => none
end

end HexCore
