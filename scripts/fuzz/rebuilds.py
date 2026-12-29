"""Builds random programs one over the other, for scripts/fuzz/fuzz.py.

A debug build keeps the code of each function, and the next build in the same
folder takes what did not change (D406). So the programs here are built in
one folder: a program, small changes of it, then another program. Each has to
print what it prints when it is built in a folder of its own.
"""
import random
import re

import gen_loops
import gen_numbers
import gen_values

PROGRAMS = [(gen_values.program, 4), (gen_values.tasks_program, 2), (gen_loops.program, 4),
            (gen_numbers.program, 2)]


def reorder(source):
    """The fields of each record type in another order."""
    def fields(found):
        each = found[2].split(", ")
        random.shuffle(each)
        return f"{found[1]}{', '.join(each)}}}"
    # Not a record that has types with commas in them.
    return re.sub(r"^(type (?:rec )?\w+ = \{)([^(){}<>]+)\}", fields, source, flags=re.M)


def renumber(source):
    """One number of the program is another one."""
    numbers = list(re.finditer(r"(?<![\w.])\d+(?![\w.])", source))
    at = random.choice(numbers)
    return f"{source[:at.start()]}{int(at[0]) ^ 1}{source[at.end():]}"


def swap(source):
    """Two functions at the top level change places."""
    parts = re.split(r"^(?=let )", source, flags=re.M)
    if len(parts) > 3:
        at = random.randrange(1, len(parts) - 2)
        parts[at], parts[at + 1] = parts[at + 1], parts[at]
    return "".join(parts)


def check(seed, trial, count=2):
    random.seed(seed)
    order = random.sample(range(len(PROGRAMS)), count)
    seeds = [random.randrange(10 ** 9) for _ in range(count)]
    changes = random.sample([reorder, renumber, renumber, swap], 2)
    # Each generator seeds `random` itself, so what comes next is chosen
    # from a seed of its own.
    for step, (at, its_seed) in enumerate(zip(order, seeds)):
        generate, size = PROGRAMS[at]
        source, expected = generate(its_seed, size)
        random.seed(f"{seed} {step}")
        for change in [None, *changes]:
            source = change(source) if change else source
            what = f"program {step + 1}{f', after {change.__name__}' if change else ''}"
            code, said = trial.build(source)
            # A binary's code is kept in a file named like it.
            for kept in (trial.folder / "target/cache").glob("alone*"):
                kept.unlink()
            alone, alone_said = trial.build(source, "alone")
            if (code, alone) == (1, 1) and change and "error: " in said:
                break           # the change is no correct program
            wrong = trial.build_problem(code, said) or trial.build_problem(alone, alone_said)
            if not wrong and change:
                ended, expected, wrote = trial.run(trial.folder / "alone")
                if ended != 0:
                    break       # as a `panic` that nothing takes
            wrong = wrong or trial.output_problem(expected)
            if wrong:
                (trial.folder / "expected").write_text(expected)
                return [f"{what}: {wrong}"]
    return []
