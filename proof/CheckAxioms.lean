import HexCore
import Lean

/-!
Prints the axioms of the main theorems, and fails when anything in the proof
stands on more than Lean's own three. `sorry` shows here as the axiom
`sorryAx`, `native_decide` as an axiom of its own.
-/

open Lean Elab Command

/-- The theorems the README tells of. -/
def mainTheorems : List Name := [
  ``HexCore.progress,
  ``HexCore.preservation,
  ``HexCore.soundness,
  ``HexCore.evalConst_runs,
  ``HexCore.ignoring_what_is_around_is_unsound,
  ``HexCore.ignoring_the_value_is_unsound,
  ``HexCore.changing_when_kept_is_unsound,
  ``HexCore.example1_never_stuck,
  ``HexCore.Counts.counting_is_right,
  ``HexCore.Counts.inserted_counts_are_right,
  ``HexCore.Counts.missing_inc_not_balanced,
  ``HexCore.Counts.missing_dec_not_balanced]

def allowed : List Name := [``propext, ``Classical.choice, ``Quot.sound]

run_cmd do
  for name in mainTheorems do
    logInfo m!"{name}: {(← liftCoreM (collectAxioms name)).toList}"
  let env ← getEnv
  let mut checked := 0
  for (name, info) in env.constants.toList do
    let some index := env.getModuleIdxFor? name | continue
    unless (`HexCore).isPrefixOf env.header.moduleNames[index.toNat]! do continue
    if info matches .axiomInfo _ then throwError "{name} is an axiom"
    let others := (← liftCoreM (collectAxioms name)).toList.filter (!allowed.contains ·)
    unless others.isEmpty do throwError "{name} stands on {others}"
    checked := checked + 1
  if checked < 100 then throwError "only {checked} definitions were found"
  logInfo m!"{checked} definitions and theorems: nothing beyond {allowed}"
