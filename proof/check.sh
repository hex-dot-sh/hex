#!/bin/sh
# Builds the proof and checks what it stands on: no `sorry`, and no axiom
# beyond Lean's own three. Needs the Lean of `lean-toolchain` on the PATH.
set -e
cd "$(dirname "$0")"
lake build --wfail
lake env lean CheckAxioms.lean
# The kernel reads every compiled proof a second time.
lake env leanchecker HexCore
echo "The proof holds."
