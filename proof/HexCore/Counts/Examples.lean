import HexCore.Counts.Insert

/-!
# The counts of some programs

The first two are counted by `insert` and run on the heap; the last two are
counted wrongly, to show that the heap sees it.
-/

namespace HexCore.Counts

/-- What is left on the heap, and the result. -/
def run (P : Prog) (n f : Nat) : Res (Word × Heap) := Counted.call P n f [] []

/-- `let xs = [7]; let ys = xs->push(8)`, and then `ys` alone, or both. -/
def pushOnce (both : Bool) : Prog := [⟨[], .set 0 (.int 7) <| .set 1 (.new 0 [0]) <|
  .set 2 (.int 8) <| .set 3 (.push 1 2) <|
  if both then .set 4 (.new 1 [1, 3]) <| .ret 4 else .ret 3⟩]

/-- Nothing else holds the array: it grows where it is. -/
theorem push_in_place : run (pushOnce false).insert 1 0 =
    .ok (.ref 0, [some ⟨1, 0, [.int 7, .int 8]⟩]) := by decide

/-- `xs` is still used: it stays as it was, and `ys` is a copy. -/
theorem push_copies : run (pushOnce true).insert 1 0 =
    .ok (.ref 2, [some ⟨1, 0, [.int 7]⟩, some ⟨1, 0, [.int 7, .int 8]⟩,
      some ⟨1, 1, [.ref 0, .ref 1]⟩]) := by decide

/-- Function 0 makes the list `Cons(3, Cons(2, Cons(1, Nil)))` and adds up
its numbers with function 1, which calls itself on the rest of the list.
`owned` says whether function 1 takes over the list. `Nil` has the tag 0,
`Cons` the tag 1. -/
def sums (owned : Bool) : Prog := [
  ⟨[], .set 0 (.new 0 []) <| .set 1 (.int 1) <| .set 2 (.new 1 [1, 0]) <|
    .set 3 (.int 2) <| .set 4 (.new 1 [3, 2]) <| .set 5 (.int 3) <| .set 6 (.new 1 [5, 4]) <|
    .set 7 (.call 1 [6]) <| .ret 7⟩,
  ⟨[owned], .test 0 0 (.set 1 (.int 0) <| .ret 1) <|
    .set 1 (.int 0) <| .set 2 (.int 1) <| .set 3 (.get 0 1) <| .set 4 (.get 0 2) <|
    .set 5 (.call 1 [4]) <| .set 6 (.add 3 5) <| .ret 6⟩]

theorem sums_scoped (owned : Bool) : (sums owned).Scoped := by
  intro g m
  simp only [sums, List.mem_cons, List.not_mem_nil, or_false] at m
  rcases m with rfl | rfl <;> cases owned <;>
    repeat first
      | exact .ret (by decide)
      | refine .set (by decide) (by first | trivial | rfl) (by decide) (by decide) ?_
      | refine .test (by decide) ?_ ?_

/-- Taken over or borrowed, all six is what comes out and all is freed. -/
theorem sums_run : ∀ owned, run (sums owned).insert 9 0 = .ok (.int 6, [none, none, none, none]) := by
  decide

/-- `xs` is taken over twice with one reference: its place is used after it
was freed. -/
def missingInc : Prog := [⟨[], .set 0 (.new 0 []) <| .set 1 (.new 1 [0]) <| .dec 1 <|
  .set 2 (.new 2 [0]) <| .set 3 (.int 0) <| .set 4 (.get 2 3) <| .ret 4⟩]

theorem missing_inc_is_seen : run missingInc 1 0 = .wrong := by decide

/-- `xs` is never given back: it stays on the heap. -/
def missingDec : Prog := [⟨[], .set 0 (.new 0 []) <| .set 1 (.int 5) <| .ret 1⟩]

theorem missing_dec_leaves_it : run missingDec 1 0 = .ok (.int 5, [some ⟨1, 0, []⟩]) := by decide

/-- So the rules refuse both. -/
theorem missing_inc_not_balanced : ¬ missingInc.Balanced := fun b => by
  obtain ⟨w, H, e, _⟩ := counting_is_right b (n := 1) (f := 0)
  exact absurd (missing_inc_is_seen.symm.trans e) (by simp)

theorem missing_dec_not_balanced : ¬ missingDec.Balanced := fun b => by
  obtain ⟨w, H, e, _, H', d, none⟩ := counting_is_right b (n := 1) (f := 0)
  cases missing_dec_leaves_it.symm.trans e
  cases d
  exact absurd (none 0) (by decide)

end HexCore.Counts
