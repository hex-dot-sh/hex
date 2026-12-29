"""Random `switch`es over random types, for scripts/fuzz/fuzz.py.

Three things are worked out in Python, by trying values of the type one by
one: whether a case is missing, whether a case is never reached, and which
case each value takes. `hex` has to agree: it may call no case unreachable
that a value reaches, and no `switch` complete that a value falls through.
Where every value of the type was tried it may not complain without a reason
either.

A pattern comes with a function that tells whether it matches a value. The
values: a number for the integers, text for `char`, `string` and `float` as
they are written, "None" or ("Some", x), ("Ok", x) or ("Error", x), a tuple
for a tuple and a record, ("array", items), and (index, payload) for a
constructor.
"""
import itertools
import random
import re

INTEGERS = {
    "u8": [0, 1, 2, 3, 4, 7, 254, 255],
    "i8": [-128, -127, -1, 0, 1, 3, 126, 127],
    "int": [-(1 << 63), -3, -1, 0, 1, 2, 5, (1 << 63) - 1],
}
SUFFIX = {"u8": "u8", "i8": "i8", "int": ""}
OTHERS = {
    "bool": ["false", "true"],
    "unit": ["()"],
    "char": ["\\u{1}", "a", "b", "c", "m", "z", "é"],
    "string": ["", "a", "b", "ab", "a string that is long enough for the heap"],
    "float": ["0.0", "1.5", "-0.0", "Float.nan", "2.5"],
}
# The scalar types all of whose values are above.
SMALL = {"bool", "unit"}
SCALARS = [*INTEGERS, *OTHERS]
NESTED = ["bool", "u8", "option", "option", "tuple", "tuple", "variant", "variant", "record",
          "array", "array", "result"]


class Types:
    """Makes types, and the declarations of the records and variants."""

    def __init__(self):
        self.declarations = []

    def name(self, prefix):
        return f"{prefix}{len(self.declarations)}"

    def any(self, depth):
        kind = random.choice(NESTED if depth else SCALARS)
        if kind in ("option", "array"):
            return kind, self.any(depth - 1)
        if kind == "result":
            return kind, self.any(depth - 1), self.any(depth - 1)
        if kind == "tuple":
            return kind, [self.any(depth - 1) for _ in range(random.choice([2, 2, 3]))]
        if kind == "record":
            fields = [self.any(depth - 1) for _ in range(random.choice([1, 2, 3]))]
            name = self.name("r")
            fields = [(f"{name}f{i}", t) for i, t in enumerate(fields)]
            self.declarations.append(f"type {name} = {{{typed(fields)}}}")
            return kind, name, fields
        if kind == "variant":
            return self.variant(depth)
        return (kind,)

    def variant(self, depth):
        """Its constructors are (shape, name, fields), a name for each field
        of a record."""
        made = []
        for i in range(random.choice([1, 2, 3, 4])):
            shape = random.choice(["none", "one", "two", "record"])
            count = {"none": 0, "one": 1, "two": 2}.get(shape, random.choice([1, 2]))
            made.append((shape, [(f"g{i}x{k}", self.any(depth - 1)) for k in range(count)]))
        name = self.name("v")
        constructors = [(shape, f"C{name}x{i}", [(f"{name}{field}", t) for field, t in fields])
                        for i, (shape, fields) in enumerate(made)]
        self.declarations.append(f"type {name} = " + " ".join(
            "| " + constructor + {"none": "", "record": f"({{{typed(fields)}}})"}.get(
                shape, f"({', '.join(type_text(t) for _, t in fields)})")
            for shape, constructor, fields in constructors))
        return "variant", name, constructors


def typed(fields):
    return ", ".join(f"{name}: {type_text(t)}" for name, t in fields)


def type_text(t):
    kind = t[0]
    if kind in ("option", "array", "result"):
        return f"{kind}<{', '.join(type_text(part) for part in t[1:])}>"
    if kind == "tuple":
        return f"({', '.join(type_text(part) for part in t[1])})"
    return t[1] if kind in ("record", "variant") else kind


def product(lists, most):
    """Some of the ways to take one of each list; whether it is all."""
    total = 1
    for each, _ in lists:
        total *= len(each)
    complete = all(all_ for _, all_ in lists)
    if total <= most:
        return list(itertools.product(*(each for each, _ in lists))), complete
    chosen = (tuple(random.choice(each) for each, _ in lists) for _ in range(most))
    return list({repr(value): value for value in chosen}.values()), False


def values(t, most=60):
    """Values of `t`, and whether they are all there are."""
    kind = t[0]
    if kind in INTEGERS:
        return INTEGERS[kind], False
    if kind in OTHERS:
        return OTHERS[kind], kind in SMALL
    if kind == "option":
        held, complete = values(t[1], most - 1)
        return ["None"] + [("Some", x) for x in held], complete
    if kind == "result":
        (good, all_good), (bad, all_bad) = values(t[1], most // 2), values(t[2], most // 2)
        return [("Ok", x) for x in good] + [("Error", x) for x in bad], all_good and all_bad
    if kind == "tuple":
        return product([values(part, most) for part in t[1]], most)
    if kind == "record":
        return product([values(part, most) for _, part in t[2]], most)
    if kind == "array":
        items, _ = values(t[1], 8)
        items = items if len(items) <= 6 else random.sample(items, 6)
        return [("array", x) for count in range(4)
                for x in product([(items, True)] * count, max(1, most // 4))[0]], False
    out, complete = [], True
    for i, (_, _, fields) in enumerate(t[2]):
        payloads, all_ = product(
            [values(part, most) for _, part in fields], max(4, most // len(t[2])))
        out += [(i, payload) for payload in payloads]
        complete &= all_
    return out, complete


def texts(fields, value):
    return [value_text(t, x) for (_, t), x in zip(fields, value)]


def record_text(fields, value):
    return "{" + ", ".join(
        f"{name}: {text}" for (name, _), text in zip(fields, texts(fields, value))) + "}"


def value_text(t, value):
    kind = t[0]
    if kind in INTEGERS:
        return f"({value}{SUFFIX[kind]})" if value < 0 else f"{value}{SUFFIX[kind]}"
    if kind == "char":
        return f"'{value}'"
    if kind == "string":
        return f'"{value}"'
    if kind in OTHERS:
        return f"({value})" if kind == "float" else value
    if kind == "option":
        return "None" if value == "None" else f"Some({value_text(t[1], value[1])})"
    if kind == "result":
        return f"{value[0]}({value_text(t[1 if value[0] == 'Ok' else 2], value[1])})"
    if kind == "tuple":
        return f"({', '.join(value_text(part, x) for part, x in zip(t[1], value))})"
    if kind == "record":
        return record_text(t[2], value)
    if kind == "array":
        return f"[{', '.join(value_text(t[1], x) for x in value[1])}]"
    shape, name, fields = t[2][value[0]]
    if shape == "none":
        return name
    if shape == "record":
        return f"{name}({record_text(fields, value[1])})"
    return f"{name}({', '.join(texts(fields, value[1]))})"


def as_float(text):
    return "nan" if text == "Float.nan" else abs(float(text))   # -0.0 is 0.0


def every(tests):
    """Whether each test holds for the value at its place."""
    return lambda value: all(test(x) for test, x in zip(tests, value))


def pattern(t, inside=False, names=True):
    """A pattern for `t`, and the function that tells what it matches. The
    parts of an or-pattern have no `names`: all would need the same."""
    kind, chosen = t[0], random.random()
    if chosen < (.3 if inside else .12):
        return "_", lambda value: True
    if chosen < (.36 if inside else .2):
        return f"_x{random.randrange(10 ** 9)}" if names else "_", lambda value: True
    if chosen < (.46 if inside else .32):
        parts = [pattern(t, True, False) for _ in range(random.choice([2, 2, 3]))]
        text = " | ".join(text for text, _ in parts)
        return (f"({text})" if inside else text,
                lambda value: any(test(value) for _, test in parts))
    if chosen < .5 and inside and names:
        text, test = pattern(t, True)
        if " as " not in text:
            text = f"({text} as _x{random.randrange(10 ** 9)})"
        return text, test
    if kind in INTEGERS or kind == "char":
        return scalar_pattern(kind)
    if kind in OTHERS:
        # A pattern is a literal: `Float.nan` is none.
        value = random.choice([x for x in OTHERS[kind] if x != "Float.nan"])
        if kind == "float":
            return value, lambda x: as_float(x) == as_float(value)
        return f'"{value}"' if kind == "string" else value, lambda x: x == value
    if kind == "option" and random.random() < .35:
        return "None", lambda value: value == "None"
    if kind in ("option", "result"):
        name, held = random.choice([("Some", t[1])] if kind == "option"
                                   else [("Ok", t[1]), ("Error", t[2])])
        text, test = pattern(held, True, names)
        return f"{name}({text})", lambda value: value[0] == name and test(value[1])
    if kind == "tuple":
        parts = [pattern(part, True, names) for part in t[1]]
        return f"({', '.join(text for text, _ in parts)})", every([test for _, test in parts])
    if kind == "record":
        return record_pattern(t[2], names)
    if kind == "array":
        return array_pattern(t[1], names)
    at = random.randrange(len(t[2]))
    shape, name, fields = t[2][at]
    if shape == "none":
        return name, lambda value: value[0] == at
    if shape == "record":
        text, test = record_pattern(fields, names)
        return f"{name}({text})", lambda value: value[0] == at and test(value[1])
    parts = [pattern(part, True, names) for _, part in fields]
    test = every([test for _, test in parts])
    return (f"{name}({', '.join(text for text, _ in parts)})",
            lambda value: value[0] == at and test(value[1]))


def scalar_pattern(kind):
    """A number or a `char`, or a range of them."""
    known = OTHERS[kind][1:] if kind == "char" else INTEGERS[kind]

    def text(value):
        return f"'{value}'" if kind == "char" else f"{value}{SUFFIX[kind]}"
    if random.random() < .5:
        value = random.choice(known)
        return text(value), lambda x: x == value
    low, high = sorted(random.sample(known, 2))
    if kind == "char":
        return (f"{text(low)}..{text(high)}",
                lambda x: low <= ("\x01" if x == "\\u{1}" else x) <= high)
    return f"{text(low)}..{text(high)}", lambda x: low <= x <= high


def record_pattern(fields, names):
    chosen = [i for i in range(len(fields)) if random.random() < .75] or [0]
    parts = [(i, fields[i][0], *pattern(fields[i][1], True, names)) for i in chosen]
    return ("{" + ", ".join(f"{name}: {text}" for _, name, text, _ in parts) + "}",
            lambda value: all(test(value[i]) for i, _, _, test in parts))


def array_pattern(item, names):
    parts = [pattern(item, True, names) for _ in range(random.choice([0, 1, 1, 2, 3]))]
    rest, count = random.random() < .5, len(parts)
    items = [text for text, _ in parts]
    if rest:
        items.append(f"..._x{random.randrange(10 ** 9)}" if names else "..._")
    test = every([test for _, test in parts])
    return (f"[{', '.join(items)}]",
            lambda value: (len(value[1]) >= count if rest else len(value[1]) == count)
            and test(value[1]))


class Switch:
    """A `switch` over a value of `type`. `arms` are (pattern, test, guard),
    where a guard is the text ` if n > 2` or none."""

    def __init__(self, types):
        self.type = types.any(random.choice([1, 2, 2, 3]))
        self.values, self.complete = values(self.type)
        self.arms = [(*pattern(self.type), random.choice(["", "", "", "", " if n > 2"]))
                     for _ in range(random.randrange(2, 8))]
        # The arm that takes each value whatever the guards say, or None.
        self.takes = [next((i for i, (_, test, guard) in enumerate(self.arms)
                            if not guard and test(value)), None) for value in self.values]

    def text(self, i):
        return [f"let switch{i} = (v: {type_text(self.type)}, n: int): int => switch v {{",
                *(f"| {text}{guard} => {k} + n * 0"
                  for k, (text, _, guard) in enumerate(self.arms)), "}"]

    def reaches(self, k):
        """A value that gets to the arm `k`, or None."""
        test = self.arms[k][1]
        return next((value for value, taken in zip(self.values, self.takes)
                     if test(value) and (taken is None or taken >= k)), None)

    def problems(self, missing, unreachable):
        """Where `hex` and Python differ: whether it says that a case is
        missing, and the arms it calls unreachable."""
        out = []
        falls = next((value for value, taken in zip(self.values, self.takes) if taken is None),
                     None)
        if falls is not None and not missing:
            out.append(f"{value_text(self.type, falls)} matches no case, and hex accepts it")
        if missing and self.complete and falls is None:
            out.append("every value has a case, and hex says that one is missing")
        for k, (text, _, _) in enumerate(self.arms):
            value = self.reaches(k)
            if k in unreachable and value is not None:
                out.append(f"{value_text(self.type, value)} reaches `{text}`, "
                           "which hex calls unreachable")
            if k not in unreachable and value is None and self.complete:
                out.append(f"no value reaches `{text}`, and hex does not say so")
        return out

    def runs(self, missing, unreachable):
        """Leaves out what has an error or a warning, to run the rest."""
        self.arms = [arm for k, arm in enumerate(self.arms) if k not in unreachable]
        if missing:
            self.arms.append(("_", lambda value: True, ""))

    def chosen(self, value, n):
        return next(k for k, (_, test, guard) in enumerate(self.arms)
                    if test(value) and (not guard or n > 2))


SAID = re.compile(r"^(error|warning): (.*)\n\s*--> \w+\.hex:(\d+):", re.M)


def check(seed, trial, count=16):
    random.seed(seed)
    types = Types()
    switches = [Switch(types) for _ in range(count)]

    # What `hex` says of them, by the line it points at.
    lines, places = list(types.declarations), {}
    for i, switch in enumerate(switches):
        for k, line in enumerate(switch.text(i)):
            lines.append(line)
            places[len(lines)] = i, k - 1
    main = "pub let main = (_args: array<string>): result<unit, Error.t> => {"
    code, said = trial.build("\n".join([*lines, main, "Ok()", "}", ""]), "warned")
    if code not in (0, 1) or "internal error" in said or "panicked" in said:
        return [f"hex build: exit {code}:\n{said[-900:]}"]
    missing, unreachable = set(), [set() for _ in switches]
    for level, message, line in SAID.findall(said):
        i, k = places.get(int(line), (None, None))
        if level == "error" and k == -1 and "does not handle every" in message:
            missing.add(i)
        elif level == "warning" and k is not None and k >= 0 and "unreachable" in message:
            unreachable[i].add(k)
        else:
            return [f"hex build: not expected: {level}: {message} (line {line})"]
    found = [f"switch{i}: {problem}" for i, switch in enumerate(switches)
             for problem in switch.problems(i in missing, unreachable[i])]

    # Which case each value takes.
    lines, expected = list(types.declarations), []
    for i, switch in enumerate(switches):
        switch.runs(i in missing, unreachable[i])
        lines += switch.text(i)
    lines.append(main)
    for i, switch in enumerate(switches):
        held = ", ".join(value_text(switch.type, value) for value in switch.values)
        lines += [f"let values{i}: array<{type_text(switch.type)}> = [{held}]",
                  f"for v in values{i} {{ Console.log(`{i} ${{switch{i}(v, 1)}} "
                  f"${{switch{i}(v, 5)}}`) }}"]
        expected += [f"{i} {switch.chosen(value, 1)} {switch.chosen(value, 5)}"
                     for value in switch.values]
    return found + trial.prints("\n".join([*lines, "Ok()", "}", ""]), "\n".join(expected) + "\n")
