"""Random programs about loops over arrays, for scripts/fuzz/fuzz.py.

Indexes in and out of range, arrays that change and grow inside the loop over
them, also from a closure the loop calls, and numbers that overflow: a release
build leaves out the bounds and overflow checks it can prove, and a wrong
proof shows as an output that differs. Each function runs in `Task.isolate`, twice: with two arrays, and
with one array given for both.

Every piece of a program comes with a function that does the same in Python,
on `env`, a dict of the variables; an array is a tuple there.
"""
import operator
import random


class Panic(Exception):
    pass


class Break(Exception):
    pass


class Continue(Exception):
    pass


class TooLong(Exception):
    pass


ARITHMETIC = {"+": operator.add, "-": operator.sub, "*": operator.mul}
COMPARISONS = {"<": operator.lt, "<=": operator.le, ">": operator.gt, ">=": operator.ge,
               "==": operator.eq, "!=": operator.ne}
steps = 0
names = 0


def step():
    global steps
    steps += 1
    if steps > 4000:
        raise TooLong


def fresh(prefix):
    global names
    names += 1
    return f"{prefix}{names}"


def fits(value):
    """`value`, or the panic of an `int` that overflows."""
    if not -2**63 <= value < 2**63:
        raise Panic
    return value


def divided(a, b):
    """`a / b` as Hex rounds it, towards zero."""
    quotient = abs(a) // abs(b)
    return quotient if (a < 0) == (b < 0) else -quotient


def literal(value):
    return f"({value})" if value < 0 else str(value)


class Scope:
    """The names the code at one place can use."""

    def __init__(self, ints=(), mut_ints=(), arrays=(), mut_arrays=(), loop=False):
        self.ints, self.mut_ints = list(ints), list(mut_ints)
        self.arrays, self.mut_arrays = list(arrays), list(mut_arrays)
        self.loop = loop

    def inner(self):
        return Scope(self.ints, self.mut_ints, self.arrays, self.mut_arrays, self.loop)

    def body_of_loop(self, index):
        inner = self.inner()
        inner.ints.append(index)
        inner.loop = True
        return inner

    def any_array(self):
        return random.choice(self.arrays + self.mut_arrays)


def number(scope, depth):
    chosen = random.random()
    arrays = scope.arrays + scope.mut_arrays
    if depth <= 0 or chosen < .35:
        ints = scope.ints + scope.mut_ints
        if ints and random.random() < .75:
            name = random.choice(ints)
            return name, lambda env: env[name]
        value = random.choice([0, 1, 2, 3, -1, 5, 7])
        return literal(value), lambda env: value
    if chosen < .5 and arrays:
        name = random.choice(arrays)
        return f"{name}->Array.length", lambda env: len(env[name])
    if chosen < .72 and arrays:
        name = random.choice(arrays)
        at, at_run = number(scope, depth - 1)
        checked = chosen < .62

        def read(env):
            i = at_run(env)
            if 0 <= i < len(env[name]):
                return env[name][i]
            return throw(Panic) if checked else 9
        return f"{name}->Array.unsafeGet({at})" if checked else f"({name}[{at}] ?? 9)", read
    left, left_run = number(scope, depth - 1)
    right, right_run = number(scope, depth - 1)
    sign = random.choice("++--*%/")
    if sign in "%/":
        by = random.choice([2, 3, 4, 7, -3])

        def divide(env):
            value = left_run(env)
            quotient = divided(value, by)
            return fits(quotient) if sign == "/" else value - quotient * by
        return f"({left} {sign} {literal(by)})", divide
    return (f"({left} {sign} {right})",
            lambda env: fits(ARITHMETIC[sign](left_run(env), right_run(env))))


def throw(why):
    raise why


def condition(scope):
    left, left_run = number(scope, 1)
    right, right_run = number(scope, 1)
    sign = random.choice(["<", "<=", ">", ">=", "==", "!="])
    text = f"{left} {sign} {right}"

    def run(env):
        return COMPARISONS[sign](left_run(env), right_run(env))
    if random.random() >= .25:
        return text, run
    other, other_run = condition(scope)
    if random.random() < .6:
        return f"({text}) && ({other})", lambda env: run(env) and other_run(env)
    return f"({text}) || ({other})", lambda env: run(env) or other_run(env)


def block(scope, count, depth):
    made = [statement(scope, depth) for _ in range(count)]
    made = [each for each in made if each] or [("let _ = 0", lambda env: None)]

    def run(env):
        for _, each_run in made:
            step()
            each_run(env)
    return "\n".join(text for text, _ in made), run


def statement(scope, depth):
    """One statement, or None when nothing in reach suits the chosen one."""
    chosen = random.random()
    arrays = scope.arrays + scope.mut_arrays
    if chosen < .10:
        value, value_run = number(scope, 2)
        name, mutable = fresh("n"), random.random() < .6
        (scope.mut_ints if mutable else scope.ints).append(name)
        return (f"let {'mut ' if mutable else ''}{name} = {value}",
                lambda env: env.update({name: value_run(env)}))
    if chosen < .25 and scope.mut_ints:
        name = random.choice(scope.mut_ints)
        value, value_run = number(scope, 2)
        return f"{name} = {value}", lambda env: env.update({name: value_run(env)})
    if chosen < .47 and scope.mut_arrays:
        return set_element(scope)
    if chosen < .56 and scope.mut_arrays:
        name = random.choice(scope.mut_arrays)
        value, value_run = number(scope, 1)
        first = random.random() < .2

        def add(env):
            new = (value_run(env),)
            env[name] = new + env[name] if first else env[name] + new
            if len(env[name]) > 200:
                raise TooLong
        return f"{name}->Array.{'unshift' if first else 'push'}({value})", add
    if chosen < .61 and scope.mut_arrays:
        name, first = random.choice(scope.mut_arrays), random.random() < .3
        return (f"let _ = {name}->Array.{'shift' if first else 'pop'}",
                lambda env: env.update({name: env[name][1:] if first else env[name][:-1]}))
    if chosen < .66 and arrays:
        return copy_array(scope)
    if depth <= 0:
        return None
    if chosen < .72:
        test, holds = condition(scope)
        yes, yes_run = block(scope.inner(), random.randint(1, 2), depth - 1)
        no, no_run = block(scope.inner(), 1, depth - 1)
        return (f"if {test} {{\n{yes}\n}} else {{\n{no}\n}}",
                lambda env: (yes_run if holds(env) else no_run)(env))
    if chosen < .82:
        return for_loop(scope, depth)
    if chosen < .90 and arrays:
        return closure_loop(scope, depth)
    if chosen < .94:
        return while_loop(scope, depth)
    if scope.loop:
        test, holds = condition(scope)
        word, why = ("break", Break) if random.random() < .5 else ("continue", Continue)
        return f"if {test} {{ {word} }}", lambda env: throw(why) if holds(env) else None
    return None


def set_element(scope):
    name = random.choice(scope.mut_arrays)
    at, at_run = number(scope, 1)
    value, value_run = number(scope, 2)

    def run(env):
        # Which of the two runs first shows only when both panic, and all
        # panics are printed alike.
        new, i = value_run(env), at_run(env)
        if not 0 <= i < len(env[name]):
            raise Panic
        env[name] = env[name][:i] + (new,) + env[name][i + 1:]
    return f"{name}[{at}] = {value}", run


def copy_array(scope):
    source = scope.any_array()
    if scope.mut_arrays and random.random() < .7:
        name = random.choice(scope.mut_arrays)
        return f"{name} = {source}", lambda env: env.update({name: env[source]})
    name = fresh("a")
    scope.mut_arrays.append(name)
    start, end = random.randint(0, 1), random.randint(2, 6)
    if random.random() < .4:
        return (f"let mut {name} = {source}->Array.slice({start}, {end})",
                lambda env: env.update({name: env[source][start:end]}))
    return f"let mut {name} = {source}", lambda env: env.update({name: env[source]})


def for_loop(scope, depth):
    index, down = fresh("i"), random.random() < .3
    inner = scope.body_of_loop(index)
    low, low_run = number(scope, 1)
    if scope.arrays + scope.mut_arrays and random.random() < .7:
        name, less = scope.any_array(), random.choice([0, 1, 1, 1, 2])
        high, high_run = f"{name}->Array.length - {less}", lambda env: len(env[name]) - less
    else:
        high, high_run = number(scope, 1)
    if random.random() < .6:
        low, low_run = "0", lambda env: 0
    body, body_run = block(inner, random.randint(1, 4), depth - 1)

    def run(env):
        if down:
            first, last = high_run(env), low_run(env)
            values = range(first, last - 1, -1)
        else:
            first, last = low_run(env), high_run(env)
            values = range(first, last + 1)
        for value in values:
            step()
            env[index] = value
            try:
                body_run(env)
            except Break:
                break
            except Continue:
                pass
    bounds = f"{high} downto {low}" if down else f"{low} to {high}"
    return f"for {index} in {bounds} {{\n{body}\n}}", run


def closure_loop(scope, depth):
    """A loop that calls a closure for each element of an array, which the
    closure may change: the loop goes on over the array as it was."""
    name, element = scope.any_array(), fresh("e")
    inner = scope.body_of_loop(element)
    inner.loop = False      # a `break` cannot leave a closure
    body, body_run = block(inner, random.randint(1, 4), depth - 1)
    closure = f"{element} => {{\n{body}\n}}"
    text = random.choice([f"{name}->Array.forEach({closure})", f"closureFirst({closure}, {name})"])
    if random.random() < .5:
        text = f"within(() => {{\n{text}\n}})"

    def run(env):
        for value in env[name]:
            step()
            env[element] = value
            body_run(env)
    return text, run


def while_loop(scope, depth):
    index = fresh("w")
    inner = scope.body_of_loop(index)
    by = random.randint(1, 3)
    limit, limit_run = "4", lambda env: 4
    if scope.arrays + scope.mut_arrays:
        name = scope.any_array()
        limit, limit_run = f"{name}->Array.length", lambda env: len(env[name])
    body, body_run = block(inner, random.randint(1, 3), depth - 1)
    start = random.choice([0, 0, 0, 1, -1])
    if "continue" in body:
        return None     # it would skip the step of the loop

    def run(env):
        env[index] = start
        while env[index] < limit_run(env):
            step()
            try:
                body_run(env)
            except Break:
                break
            env[index] += by
    return (f"let mut {index} = {start}\nwhile {index} < {limit} {{\n{body}\n"
            f"{index} = {index} + {by}\n}}", run)


# Too large to be put in place of a call, so that a closure stays one.
HELPERS = """let many = (n: int): unit => {
if n > 1000 { Console.log(`many ${n}`) }
if n > 2000 { Console.log(`more ${n}`) }
if n > 3000 { Console.log(`most ${n}`) }
}
let closureFirst = (f: int => unit, xs: array<int>): unit => {
many(xs->Array.length)
for i in 0 to xs->Array.length - 1 {
f(xs->Array.unsafeGet(i))
many(xs->Array.length + i)
}
}
let within = (f: () => unit): unit => {
many(1)
f()
many(2)
}"""


def function(i):
    scope = Scope(ints=["m"], mut_ints=["r"], arrays=["q"], mut_arrays=["p"])
    body, body_run = block(scope, random.randint(3, 7), 3)
    last, last_run = number(scope, 2)

    def run(p, q, m):
        global steps
        steps = 0
        env = {"p": p, "q": q, "m": m, "r": 0}
        try:
            body_run(env)
            result = last_run(env)
        except Panic:
            return "panic"
        return f"Ok(({result}, [{', '.join(map(str, env['p']))}], {env['r']}))"
    return f"""let f{i} = (mut p: array<int>, q: array<int>, m: int): (int, array<int>, int) => {{
let mut r = 0
{body}
let last = {last}
(last, p, r)
}}""", run


def program(seed, size):
    """The source of a program with `size` functions, and what it prints."""
    global names
    random.seed(seed)
    names = 0
    functions, calls, expected = [], [], []
    while len(functions) < size:
        i = len(functions)
        text, run = function(i)
        called, printed = [], []
        try:
            for _ in range(5):
                p = tuple(random.randint(0, 9) for _ in range(random.randint(0, 6)))
                q = tuple(random.randint(0, 5) for _ in range(random.randint(0, 6)))
                m = random.randint(-1, 7)
                called += [
                    f"show({i}, Task.isolate(() => f{i}({list(p)}, {list(q)}, {m})))",
                    f"show({i}, Task.isolate(() => {{ let s = {list(p)}\nf{i}(s, s, {m}) }}))"]
                printed += [f"{i} {run(p, q, m)}", f"{i} {run(p, p, m)}"]
        except TooLong:
            continue
        functions.append(text)
        calls += called
        expected += printed
    source, calls = "\n".join(functions), "\n".join(calls)
    return f"""{HELPERS}
{source}
let show = (k: int, r: result<(int, array<int>, int), Task.panic>): unit => switch r {{
| Ok(v) => Console.log(`${{k}} Ok(${{v}})`)
| Error(_) => Console.log(`${{k}} panic`)
}}
pub let main = (_args: array<string>): result<unit, Error.t> => {{
{calls}
Ok()
}}
""", "\n".join(expected) + "\n"
