---
name: hex-formal
description: Change, apply, check and wire product rules modelled with Hex's built-in `Formal` module (a `step` per module, rules in `verify...` functions, `spec/changes/` and `spec/questions.md`). Use it for a request to change a product rule or flow of such a model, to apply a change file, to model a new concept, to wire a model to routes and storage, and when a `verify...` check or `hex verify` fails with a trace.
---

# hex-formal

A project that uses this skill writes its product logic as models: a
state, actions and one pure `step` per module, and rules a product person
can read, checked by `Formal.verify` in every state a small world can
reach. A change goes through a file in `spec/changes/` before it touches
code, and what nobody decided goes to `spec/questions.md`. The skill keeps
that loop honest: no rule weakened quietly, no product question answered
by an agent, no check reported without its bounds.

`reference.md` in this folder is the reference for everything a step
uses: the layout of a project, the shape of a model, the format of change
files and of `spec/questions.md`, and the commands. Read the sections a
step names; the spec of `Formal` (Standard library, section 7, "Formal
models") wins where they differ.

## Pick the step

The step is the first argument (`/hex-formal change a guest may pay`), or
else chosen from the request. Read only that step's file.

| Step | When | Read |
| --- | --- | --- |
| `change` | product asks for a new or different behaviour, or a trace shows one is needed; write the change file, no code | `change.md` |
| `apply` | a change file in `spec/changes/` is ready to become code | `apply.md` |
| `counterexample` | a `verify...` check or `hex verify` reports a broken rule | `counterexample.md` (not written yet) |
| `model` | a new concept needs a module of its own | `model.md` (not written yet) |
| `wire` | a model needs routes, storage and the clients that run its effects | `wire.md` (not written yet) |

`counterexample.md`, `model.md` and `wire.md` do not exist yet. Until
they do: for `model` and `wire`, follow `reference.md` (sections 1 and 2)
and the hard rules below; for a broken rule, follow the hard rules below,
which say what may and may not be done with it, and write a question in
the format of `reference.md` section 5 when it is a policy and not a bug.
Say in your report that the step had no file of its own.

## The loop

1. **change**: a request or a trace becomes `spec/changes/NNN-slug.md`.
2. **apply**: the change file becomes types, `step`, rules and tests;
   `hex test` passes and the spec page differs from before exactly as the
   file says; the file moves to `spec/archive/`.
3. **counterexample**, whenever a rule breaks during apply or later: a
   bug in `step` is fixed; a policy nobody decided becomes a question.
   Then back to 1 or 2.

## Hard rules (every step)

1. **Never answer a product question.** A trace that shows a policy
   nobody decided goes to `spec/questions.md` with its trace and the
   options; the model gets at most a provisional answer, marked
   `PROVISIONAL` in the code, with a test that pins it. Pick one only so
   the work can go on, and only the reading that changes least from what
   the model does today; when none is clearly that, stop and ask. It
   stays an open question until the user answers. Why: the rules are
   worth something only if product decided them, and a patched policy
   looks decided.
2. **Never weaken a rule to pass.** A rule or witness not named under
   Change or Remove of the change file being applied is not weakened,
   renamed, moved to another list or removed; a bound (`~within`,
   `~maxDepth`, `~maxStates`, the size of `~init` and `~actions`) is not
   made smaller without the user's yes, quoted in a `World:` item
   (`reference.md` section 4). Why: a passing check over a weaker rule or
   a smaller world reads the same as a real pass.
3. **Every claim about a check carries its bounds**: quote the line
   `Formal.verify` or `Formal.sample` printed, never "verified" alone.
   Why: this is an exhaustive check of a small world, not a proof for
   every size, and a sample covers only the states its runs met.
4. **`step` stays pure**: no clock, file, database, network or random
   draw in `step` or in a rule; effects are returned, time and draws are
   data (`reference.md` section 2). Why: nothing checks it, and an impure
   `step` makes every report say nothing about production.
5. **The change file comes before the code**, for every change of a
   fact on the spec page, a fix of `step` included (`reference.md`
   section 4, "When a change file is needed"). Why: it is what product
   reads and agrees to, and what `apply` compares the result with.
6. **Start green.** `change` and `apply` begin with `hex test`; when it
   fails, stop. Why: a red model is the `counterexample` step's work or a
   bug to report, and a change built on it cannot be compared.

When a hard rule and the request conflict, stop and say so; do not pick.
