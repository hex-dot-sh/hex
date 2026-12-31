"""Random functions with up to thirty parameters, for scripts/fuzz/fuzz.py.

What does not fit in the registers goes on the stack, which a function that
is called last hands on to the next one. So each function here

- calls another one last, some hundred deep, whose parameters are more, fewer
  and of other types,
- or calls two others while it holds values of its own, and then uses those,
- or ends in what the runtime or a library of C does: text, the rest of a
  division of floats, a division of 128 bits.

Some calls go through a closure. At the end each call runs again and again, to
be ended by a panic at another depth or while it waits, and its callers release
what they hold.
"""
import math
import random

VALUES = {
    "int": [0, 1, -1, 7, 2**63 - 1, -2**63],
    "i8": [-128, 127, 5],
    "u8": [0, 255, 9],
    "i16": [-2**15, 2**15 - 1],
    "u16": [2**16 - 1, 3],
    "i32": [-2**31, 2**31 - 1, 11],
    "u32": [2**32 - 1, 2],
    "i64": [-2**63, 2**63 - 1, 4],
    "u64": [2**64 - 1, 6],
    "i128": [-2**127, 2**127 - 1, 2**64, -8],
    "u128": [2**128 - 1, 2**64 - 1, 12],
    # The rest of these by 2.0 is never 0.0, whose sign would show.
    "float": [0.5, 1.25, -3.75, 1024.5],
    "f32": [0.25, -1.5, 77.125],
    "bool": [True, False],
    "string": ["", "a", "a text that does not fit in a word"],
    "option<int>": [None, 3, -1],
    "array<int>": [(), (1, 2, 3)],
}
KINDS = list(VALUES) + ["int"] * 6 + ["float"] * 3 + ["string"] * 2
RESULTS = ["string", "string", "int", "float", "i128"]


def literal(kind, x):
    if kind == "bool":
        return str(x).lower()
    if kind == "string":
        return f'"{x}"'
    if kind == "option<int>":
        return "None" if x is None else f"Some({x})"
    if kind == "array<int>":
        return f"{list(x)}"
    if kind == "int":
        return "(-9223372036854775807 - 1)" if x == -2**63 else str(x)
    return str(x) if kind == "float" else f"{x}{kind}"


def shown(kind, x):
    if kind == "string":
        return x
    return literal(kind, x) if kind in ("bool", "option<int>", "array<int>") else str(x)


def last(k, a):
    """As `last` in the program."""
    for _ in range(k):
        a = (a * 3 + 1) % 1000
    return a


class Function:
    def __init__(self, index):
        self.index = index
        self.result = random.choice(RESULTS)
        self.kinds = [random.choice(KINDS)
                      for _ in range(random.choice([1, 5, 7, 8, 9, 10, 11, 13, 16, 21, 30]))]
        if self.result in ("float", "i128") and self.result not in self.kinds:
            self.kinds[0] = self.result


def arguments(caller, callee):
    """What `callee` is given by `caller`: a parameter's index or a value."""
    out = []
    for kind in callee.kinds:
        same = [i for i, k in enumerate(caller.kinds) if k == kind]
        if same and random.random() < .85:
            out.append(("p", random.choice(same)))
        else:
            out.append(("v", random.choice(VALUES[kind])))
    return out


def written(callee, n, args):
    given = [f"p{x}" if where == "p" else literal(kind, x)
             for kind, (where, x) in zip(callee.kinds, args)]
    if random.random() < .8:
        return f"f{callee.index}({', '.join([n] + given)})"
    names = [f"x{i}" for i in range(len(callee.kinds))]
    taken = ", ".join(f"{name}: {kind}" for name, kind in zip(names, callee.kinds))
    of = random.randrange(3)
    return (f"{{\nlet g = ({taken}) => f{callee.index}({', '.join([n] + names)})\n"
            f"let gs = [g, g, g]\n(gs[one({of})] ?? g)({', '.join(given)})\n}}")


def make(functions, f):
    """The text of `f`, and what it does: `run(n, values)`."""
    base = {
        "string": "`" + " ".join(f"${{p{i}}}" for i in range(len(f.kinds))) + "`",
        "int": " + ".join([f"p{i} % 1000" for i, k in enumerate(f.kinds) if k == "int"] + ["n"]),
        "float": f"p{f.kinds.index('float')} % one(2.0)" if f.result == "float" else "",
        "i128": f"p{f.kinds.index('i128')} / one(9i128)" if f.result == "i128" else "",
    }[f.result]

    def ends(n, values):
        if f.result == "string":
            return " ".join(shown(k, x) for k, x in zip(f.kinds, values))
        if f.result == "int":
            return n + sum(int(math.fmod(x, 1000)) if abs(x) < 2**50 else
                           (abs(x) % 1000) * (1 if x > 0 else -1)
                           for k, x in zip(f.kinds, values) if k == "int")
        x = values[f.kinds.index(f.result)]
        if f.result == "float":
            return math.fmod(x, 2.0)
        return abs(x) // 9 * (1 if x > 0 else -1)

    same = [g for g in functions if g.result == f.result]
    next_one = random.choice(same)
    next_args = arguments(f, next_one)
    first, second = random.choice(functions), random.choice(same)
    first_args, second_args = arguments(f, first), arguments(f, second)
    held = random.randint(1, 14)
    # What the third way gives of the two results and the values it held.
    sums = " + ".join(f"v{i} * {i + 1}" for i in range(held))
    uses = {
        "string": f"`${{b}}|${{a}}|${{{sums}}}`" if first.result != "string"
        else f"`${{b->short}}|${{a->short}}|${{{sums}}}`",
        "int": f"b % 1000 + {sums}",
        "float": f"b % 2.0 + Int.toFloat(({sums}) % 8)",
        "i128": f"b % 1000i128 + I128.fromInt({sums})",
    }[f.result]
    if f.result == "string" and first.result != "string":
        uses = uses.replace("${b}", "${b->short}")
    lets = "\n".join(f"let v{i} = last({i % 4}, n + {i})" for i in range(held))
    taken = "".join(f", p{i}: {kind}" for i, kind in enumerate(f.kinds))
    text = f"""f{f.index} = (n: int{taken}): {f.result} =>
if n <= 0 {{
pause(n)
{base}
}} else if n % 3 != {f.index % 3} {{
{written(next_one, "n - 1", next_args)}
}} else {{
{lets}
pause(n)
let a = {written(first, "n / 3 - 1", first_args)}
let b = {written(second, "n / 4 - 1", second_args)}
{uses}
}}"""

    def short(x):
        return x if len(x) < 40 else x[:20] + str(len(x))

    def run(n, values):
        """Another function to go on in and its arguments, or the result."""
        def given(args):
            return [values[x] if where == "p" else x for where, x in args]
        if n <= 0:
            return None, ends(n, values)
        if n % 3 != f.index % 3:
            return next_one, (n - 1, given(next_args))
        a = result(first, n // 3 - 1, given(first_args))
        b = result(second, n // 4 - 1, given(second_args))
        total = sum(last(i % 4, n + i) * (i + 1) for i in range(held))
        if f.result == "string":
            a = short(a) if first.result == "string" else shown(first.result, a)
            return None, f"{short(b)}|{a}|{total}"
        if f.result == "int":
            return None, int(math.fmod(b, 1000)) + total
        if f.result == "float":
            return None, math.fmod(b, 2.0) + total % 8
        return None, abs(b) % 1000 * (1 if b > 0 else -1) + total
    return text, run


def result(f, n, values):
    while f:
        f, x = f.run(n, values)
        if f:
            n, values = x
    return x


def program(seed, size):
    """The source of a program with `size` functions, and what it prints."""
    random.seed(seed)
    functions = [Function(i) for i in range(size)]
    texts = []
    for f in functions:
        text, f.run = make(functions, f)
        texts.append(text)
    calls, expected = [], []
    for _ in range(3 * size):
        f = random.choice(functions)
        values = [random.choice(VALUES[kind]) for kind in f.kinds]
        n = random.choice([0, 1, 2, 3, 4, 5, 20, 300])
        given = ", ".join([str(n)] + [literal(k, x) for k, x in zip(f.kinds, values)])
        calls.append(f"() => `{f.index} ${{f{f.index}({given})}}`")
        expected.append(f"{f.index} {shown(f.result, result(f, n, values))}")
    group, calls = "\nand ".join(texts), ",\n".join(calls)
    return f"""let rec last = (k: int, a: int): int => if k <= 0 {{ a }} else {{ last(k - 1, (a * 3 + 1) % 1000) }}
let rec same = (k: int, x: 'a): 'a => if k <= 0 {{ x }} else {{ same(k - 1, x) }}
let one = (x: 'a): 'a => same(2, x)
let short = (s: string): string => {{
let n = String.length(s)
if n < 40 {{ s }} else {{ `${{s->String.slice(0, 20) ?? ""}}${{n}}` }}
}}
let fuse = Shared.make(0)
let pause = (n: int): unit => {{
let left = Shared.update(fuse, x => x - 1)
if left % 4 == 0 {{ Task.sleep(~ms=0) }}
if left == 0 {{ panic(`at ${{n}}`) }}
}}
let rec {group}
let calls = [
{calls},
]
pub let main = (_args: array<string>): result<unit, Error.t> => {{
for call in calls {{ Console.log(call()) }}
for k in 1 to 12 {{
for call in calls {{
let _ = Shared.update(fuse, _ => k * k)
let _ = Task.isolate(call)
let _ = Shared.update(fuse, _ => 0)
let _ = Task.timeout(~ms=0, call)
}}
}}
for call in calls {{ Console.log(call()) }}
Ok()
}}
""", "\n".join(expected * 2) + "\n"
