---
name: hex-formal
description: Change, apply, check and wire product rules modelled with Hex's built-in `Formal` module (a `step` per module, rules in `verify...` functions, `spec/changes/` and `spec/questions.md`). Use it for a request to change a product rule or flow of such a model, to apply a change file, to model a new concept, to wire a model to routes and storage, and when a `verify...` check or `hex verify` fails with a trace, or the gate (`Formal.follow`) reports a difference.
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
| `counterexample` | `hex test` fails on a `verify...` check, or `hex verify` reports a problem (a broken rule, a witness not reached, a panic, too many states) | `counterexample.md` |
| `model` | a new concept needs a module of its own: a `## <Module> (new)` section of a change file, or the first model of a project | `model.md` |
| `wire` | a model needs routes, storage and the clients that run its effects, with a gate test (`Formal.follow`) that the program does what the model says; or that gate reports a difference | `wire.md` |

**One request may need several steps.** "Make the tickets run", on a
model with no `App`, is `change` (an `## App (new)` section), then
`apply` with `model` inside it, then `wire`. Do them in the order of the
loop below, read each step's file when you reach it, and finish each one,
its checks and its report, before the next. A stop in one step (a hard
rule, a question that has no provisional answer) ends the chain there:
report what was finished and which steps were not started.

## The loop

1. **change**: a request or a trace becomes `spec/changes/NNN-slug.md`.
2. **apply**: the change file becomes types, `step`, rules and tests;
   `hex test` passes and the spec page differs from before exactly as the
   file says; the file moves to `spec/archive/`. A new module is written
   with `model` inside this step; the first model of a project is
   `model` alone, with nothing to compare.
3. **counterexample**, whenever a check reports a problem, during apply
   or later: classified by sources, a bug in `step` is fixed, and a rule
   that disagrees with a source or a step nobody decided becomes a
   question. A fix that changes the page goes back to 1.
4. **wire**, once a model must run: clients, tables and routes, and a
   gate in `hex test` that sends the model's sequences through the real
   routes. From then on every `apply` runs the gate, and a difference it
   reports is fixed in the shell, never in the model unless a change
   file says so.

## Hard rules (every step)

1. **Never answer a product question.** A trace that shows a policy
   nobody decided goes to `spec/questions.md` with its trace and the
   options; the model gets at most a provisional answer, marked
   `PROVISIONAL` in the code, with a test that pins it. Pick one only so
   the work can go on, and only the reading that changes least from what
   the model does today; when none is clearly that, stop and ask. Where
   there is no today (a pair of status and action no source covers in a
   new module), it is to reject the action and leave the state as it
   is, without stopping, unless rejecting is itself a policy somebody
   would notice (money, access): then stop and ask. It stays an open
   question until the user answers; when the user cannot be reached, the
   question written and the stop reported are the finished work of the
   step. Why: the rules are worth something only if product decided
   them, and a patched policy looks decided.
2. **Never weaken a rule to pass.** A rule or witness not named under
   Change or Remove of the change file being applied is not weakened,
   renamed, moved to another list or removed; a bound (`~within`,
   `~maxDepth`, `~maxStates`, the size of `~init` and `~actions`) is not
   made smaller without the user's yes, quoted in a `World:` item
   (`reference.md` section 4). Why: a passing check over a weaker rule or
   a smaller world reads the same as a real pass.
3. **Every claim about a check carries its bounds**: quote the line
   `Formal.verify`, `Formal.sample` or `Formal.follow` printed, never
   "verified" alone. Why: this is an exhaustive check of a small world,
   not a proof for every size, a sample covers only the states its runs
   met, and the gate only the states its report reached.
4. **`step` stays pure**: no clock, file, database, network or random
   draw in `step` or in a rule; effects are returned, time and draws are
   data (`reference.md` section 2). Why: nothing checks it, and an impure
   `step` makes every report say nothing about production.
5. **The change file comes before the code**, for every change of a
   fact on the spec page, including a fix of `step` that changes one
   (`reference.md` section 4, "When a change file is needed"). Why: it is what product
   reads and agrees to, and what `apply` compares the result with.
6. **`change` and `apply` start green.** Both begin with `hex test`; when
   it fails, they stop. A red `verify...` check is not a stop for the
   skill: it is the entry to `counterexample`. Why: a change built on a
   red model cannot be compared with what was there.

When a hard rule and the request conflict, stop and say so; do not pick.
