"""Random functions that end in calls of each other, for scripts/fuzz/fuzz.py.

A tail call never grows the stack, whatever is around it: `return`, `if`,
`switch`, a block, `&&`, `||`, `??`, a loop, a closure. So each group of
functions here goes 40,000 calls deep, more than the stack has room for, and
what it gives in the end is worked out in Python. Between the tail calls are
calls that are none, whose results are used, or not: LLVM makes loops of
some, and once broke the tail calls beside them.

A piece of a program is its text with a function that does the same on `env`,
a dict of the variables; a tail call gives a `Next` there.
"""
import random

DEEP = 40_000
TYPES = {
    "int": "0",
    "bool": "false",
    "string": '""',
    "unit": "()",
    "float": "0.5",
    "i128": "0i128",
    "option<int>": "None",
    "result<string, int>": "Error(0)",
    "two": "Neither",
    "point": "{x: 0, name: \"\"}",
    "(int, string)": '(0, "")',
    "array<int>": "[]",
}
RESULTS = ["int"] * 4 + ["bool"] * 3 + ["option<int>"] * 2 + ["result<string, int>"] * 2 + [
    "two"] * 2 + ["unit", "float", "i128", "string", "point", "(int, string)", "array<int>"]
KINDS = ["int"] * 4 + ["float"] * 2 + ["string"] * 2 + [t for t in TYPES if t != "unit"]
HEAD = """type two = Left(int) | Right(string, int) | Neither
type point = {x: int, name: string}

"""


class Next:
    """The call that a function ends in."""

    def __init__(self, function, args):
        self.function, self.args = function, args


class Function:
    def __init__(self, name, result):
        self.name, self.result = name, result
        count = random.choice([0, 1, 1, 2, 2, 3, 4, 6, 9, 12])
        self.params = [(f"p{i}", random.choice(KINDS)) for i in range(count)]


def called(function, args):
    """What `function` gives, without a stack for its tail calls."""
    while True:
        env = {name: x for (name, _), x in zip([("n", "int")] + function.params, args)}
        given = function.does(env)
        if not isinstance(given, Next):
            return given
        function, args = given.function, given.args


def shown(kind, x):
    """As `${}` shows a value."""
    if kind == "unit":
        return "()"
    if kind == "bool":
        return str(x).lower()
    if kind == "string":
        return x
    return inside(kind, x)


def inside(kind, x):
    if kind == "string":
        return f'"{x}"'
    if kind == "option<int>":
        return "None" if x is None else f"Some({x})"
    if kind == "result<string, int>":
        return f'Ok("{x[1]}")' if x[0] else f"Error({x[1]})"
    if kind == "two":
        if x is None:
            return "Neither"
        return f"Left({x[0]})" if len(x) == 1 else f'Right("{x[0]}", {x[1]})'
    if kind == "point":
        return f'{{x: {x[0]}, name: "{x[1]}"}}'
    if kind == "(int, string)":
        return f'({x[0]}, "{x[1]}")'
    if kind == "array<int>":
        return f"[{', '.join(map(str, x))}]"
    return str(x)


class Body:
    """Makes the body of one function of a group."""

    def __init__(self, function, group):
        self.function, self.group = function, group
        self.names = 0

    def fresh(self):
        self.names += 1
        return f"v{self.names}"

    def of(self, scope, kind):
        """A variable of `scope` of the type `kind`, or None."""
        found = [name for name, k in scope if k == kind]
        return random.choice(found) if found else None

    # Values, which take a few steps and call nothing.

    def number(self, scope, deep=1):
        """An `int` from 0 to 999."""
        pick = random.randrange(7)
        name = self.of(scope, "int")
        if pick == 0 or not name:
            k = random.randrange(1000)
            return str(k), lambda env: k
        if pick < 3 or not deep:
            k = random.choice([2, 3, 10, 1000])
            return f"({name} % {k})", lambda env: env[name] % k
        if pick == 3 and (text := self.of(scope, "string")):
            return f"String.length({text})", lambda env: len(env[text])
        if pick == 4 and (xs := self.of(scope, "array<int>")):
            return f"Array.length({xs})", lambda env: len(env[xs])
        if pick == 5 and (o := self.of(scope, "option<int>")):
            k = random.randrange(9)
            return f"(({o} ?? {k}) % 1000)", lambda env: (
                k if env[o] is None else env[o]) % 1000
        (a, a_does), (b, b_does) = self.number(scope, 0), self.number(scope, 0)
        k = random.randint(1, 5)
        return f"(({a} * {k} + {b}) % 1000)", lambda env: (a_does(env) * k + b_does(env)) % 1000

    def text(self, scope):
        number, does = self.number(scope)
        word = random.choice(["a", "word", "a text of more than one word"])
        return random.choice([
            (f'"{word}"', lambda env: word),
            (f"`{word}${{{number}}}`", lambda env: f"{word}{does(env)}"),
        ])

    def value(self, scope, kind):
        name = self.of(scope, kind)
        if name and random.random() < .5:
            return name, lambda env: env[name]
        number, does = self.number(scope)
        if kind == "int":
            return number, does
        if kind == "bool":
            return self.condition(scope)
        if kind == "string":
            return self.text(scope)
        if kind == "unit":
            return "()", lambda env: ()
        if kind == "float":
            return f"(Int.toFloat({number}) + 0.5)", lambda env: does(env) + .5
        if kind == "i128":
            return (f"(I128.fromInt({number}) * 18446744073709551617i128)",
                    lambda env: does(env) * (2**64 + 1))
        if kind == "option<int>":
            return random.choice([("None", lambda env: None), (f"Some({number})", does)])
        if kind == "array<int>":
            other, other_does = self.number(scope)
            return random.choice([
                ("[]", lambda env: ()),
                (f"[{number}, {other}]", lambda env: (does(env), other_does(env))),
            ])
        text, text_does = self.text(scope)
        if kind == "result<string, int>":
            return random.choice([(f"Ok({text})", lambda env: (True, text_does(env))),
                                  (f"Error({number})", lambda env: (False, does(env)))])
        if kind == "two":
            return random.choice([
                ("Neither", lambda env: None),
                (f"Left({number})", lambda env: (does(env),)),
                (f"Right({text}, {number})", lambda env: (text_does(env), does(env)))])
        both = lambda env: (does(env), text_does(env))
        if kind == "point":
            # The type is that of what it is given to.
            return f"{{x: {number}, name: {text}}}", both
        return f"({number}, {text})", both

    def condition(self, scope):
        """A `bool`, rarely true for most, so that the calls go deep."""
        k = random.choice([2, 3, 4, 7, 50])
        r = random.randrange(k)
        pick = random.randrange(5)
        if pick == 0 and (name := self.of(scope, "bool")):
            return name, lambda env: env[name]
        if pick == 1 and (name := self.of(scope, "option<int>")):
            return f"{name} == None", lambda env: env[name] is None
        if pick == 2:
            number, does = self.number(scope)
            return f"{number} % {k} == {r}", lambda env: does(env) % k == r
        return f"n % {k} == {r}", lambda env: env["n"] % k == r

    # Calls.

    def arguments(self, scope, callee):
        return [self.value(scope, kind) for _, kind in callee.params]

    def plain(self, scope, callee):
        """A call that is no tail call, at most three deep."""
        given = self.arguments(scope, callee)
        texts = ", ".join(["(n - 1) % 4"] + [text for text, _ in given])
        return (f"{callee.name}({texts})", lambda env: called(
            callee, [(env["n"] - 1) % 4] + [does(env) for _, does in given]))

    def tail(self, scope):
        """A call of a function that gives the same, with a smaller `n`."""
        same = [f for f in self.group if f.result == self.function.result]
        callee = random.choice(same)
        given = self.arguments(scope, callee)
        does = lambda env: Next(callee, [env["n"] - 1] + [does(env) for _, does in given])
        texts = [text for text, _ in given]
        way = random.randrange(8)
        if way == 0:
            # Through a closure, whose call is the last thing `callIt` does.
            return f"callIt(m => {', '.join(texts).join([callee.name + '(m, ', ')'])}, n - 1)", does
        if way == 1:
            f = self.fresh()
            return (f"{{\nlet {f} = () => {callee.name}({', '.join(['n - 1'] + texts)})\n{f}()\n}}",
                    does)
        return f"{callee.name}({', '.join(['n - 1'] + texts)})", does

    # What a function returns.

    def end(self, scope, deep=3):
        """An expression whose value the function returns."""
        kind = self.function.result
        pick = random.randrange(12)
        if deep == 0 or pick < 3:
            return self.tail(scope)
        if pick < 5:
            cond, holds = self.condition(scope)
            (a, a_does), (b, b_does) = self.end(scope, deep - 1), self.leaf(scope, deep - 1)
            if random.random() < .5:
                (a, a_does), (b, b_does) = (b, b_does), (a, a_does)
            return (f"if {cond} {{ {a} }} else {{ {b} }}",
                    lambda env: a_does(env) if holds(env) else b_does(env))
        if pick < 7:
            return self.switch(scope, deep)
        if pick == 7:
            v = self.fresh()
            k = random.choice([k for k in TYPES if k not in ("unit", "point")])
            text, does = self.value(scope, k)
            end, end_does = self.end(scope + [(v, k)], deep - 1)
            return (f"{{\nlet {v}: {k} = {text}\n{end}\n}}",
                    lambda env: end_does({**env, v: does(env)}))
        if pick == 8:
            # `return` in an expression that is returned.
            end, does = self.end(scope, deep - 1)
            return f"{{\nreturn {end}\n}}", does
        if pick == 9 and kind == "bool":
            cond, holds = self.condition(scope)
            end, does = self.end(scope, deep - 1)
            if random.random() < .5:
                return f"({cond}) && ({end})", lambda env: holds(env) and does(env)
            return f"({cond}) || ({end})", lambda env: holds(env) or does(env)
        if pick == 9 and kind in ("int", "string"):
            # A `None` for most of the calls.
            cond, holds = self.condition(scope)
            some, some_does = self.value(scope, kind)
            end, does = self.end(scope, deep - 1)
            k, l = random.choice([50, 7]), random.randrange(7)
            return (f"(if n % {k} == {l} && {cond} {{ Some({some}) }} else {{ None }}) ?? ({end})",
                    lambda env: some_does(env) if env["n"] % k == l and holds(env) else does(env))
        return self.tail(scope)

    def leaf(self, scope, deep):
        """As `end`, but also a value, which ends the calls: seldom."""
        if random.random() < .04:
            return self.value(scope, self.function.result)
        return self.end(scope, deep)

    def switch(self, scope, deep):
        kinds = [k for k in ("option<int>", "result<string, int>", "two") if self.of(scope, k)]
        kind = random.choice(kinds + ["int"])
        if kind == "int":
            k = random.randint(2, 4)
            ends = [self.end(scope, deep - 1) for _ in range(k)]
            arms = [f"| {i if i < k - 1 else '_'} => {end}" for i, (end, _) in enumerate(ends)]
            return (f"switch n % {k} {{\n" + "\n".join(arms) + "\n}",
                    lambda env: ends[env["n"] % k][1](env))
        on, a, b = self.of(scope, kind), self.fresh(), self.fresh()
        if kind == "option<int>":
            some, some_does = self.end(scope + [(a, "int")], deep - 1)
            none, none_does = self.end(scope, deep - 1)
            return (f"switch {on} {{\n| Some({a}) => {some}\n| None => {none}\n}}",
                    lambda env: none_does(env) if env[on] is None
                    else some_does({**env, a: env[on]}))
        if kind == "two":
            left, left_does = self.end(scope + [(a, "int")], deep - 1)
            right, right_does = self.end(scope + [(a, "string"), (b, "int")], deep - 1)
            neither, neither_does = self.end(scope, deep - 1)

            def does(env):
                x = env[on]
                if x is None:
                    return neither_does(env)
                if len(x) == 1:
                    return left_does({**env, a: x[0]})
                return right_does({**env, a: x[0], b: x[1]})
            return (f"switch {on} {{\n| Left({a}) => {left}\n| Right({a}, {b}) => {right}\n"
                    f"| Neither => {neither}\n}}", does)
        ok, ok_does = self.end(scope + [(a, "string")], deep - 1)
        error, error_does = self.end(scope + [(a, "int")], deep - 1)
        return (f"switch {on} {{\n| Ok({a}) => {ok}\n| Error({a}) => {error}\n}}",
                lambda env: (ok_does if env[on][0] else error_does)({**env, a: env[on][1]}))

    def statement(self, scope):
        """A statement: its text, what it does to `env` (which gives what the
        function returns, or `self` when it goes on), and the new scope."""
        goes_on = self
        pick = random.randrange(8)
        k = random.choice([3, 11, 100, 1000])
        r = random.randrange(k)
        if pick < 3:
            cond, holds = self.condition(scope)
            end, does = self.end(scope, 2)
            return (f"if {cond} {{ return {end} }}",
                    lambda env: does(env) if holds(env) else goes_on, scope)
        if pick == 3:
            # A result that is not used, and something else after it.
            call, call_does = self.plain(scope, random.choice(self.group))
            end, does = self.leaf(scope, 1) if k < 1000 else self.value(
                scope, self.function.result)
            return (f"if n % {k} == {r} {{\nlet _ = {call}\nreturn {end}\n}}",
                    lambda env: does(env) if env["n"] % k == r else goes_on, scope)
        if pick == 4:
            callee = random.choice(self.group)
            call, call_does = self.plain(scope, callee)
            v = self.fresh()

            def keeps(env):
                env[v] = call_does(env)
                return goes_on
            return f"let {v} = {call}", keeps, scope + [(v, callee.result)]
        if pick == 5:
            # Out of a loop.
            i = self.fresh()
            end, does = self.end(scope + [(i, "int")], 1)
            at = random.randrange(4)

            def loops(env):
                if env["n"] % k == r and at < 3:
                    return does({**env, i: at})
                return goes_on
            return (f"for {i} in 0 to 2 {{\nif {i} == {at} && n % {k} == {r} {{ return {end} }}\n}}",
                    loops, scope)
        v = self.fresh()
        kind = random.choice([k for k in TYPES if k != "unit"])
        text, does = self.value(scope, kind)

        def binds(env):
            env[v] = does(env)
            return goes_on
        return f"let {v}: {kind} = {text}", binds, scope + [(v, kind)]

    def make(self):
        f = self.function
        scope = [("n", "int")] + f.params
        last, last_does = self.value(scope, f.result)
        # Reached at the end of the calls, and by the calls of a few steps.
        lines, steps = [f"if n <= 0 {{ return {last} }}"], []
        for _ in range(random.randint(0, 4)):
            text, does, scope = self.statement(scope)
            lines.append(text)
            steps.append(does)
        end, end_does = self.end(scope)
        lines.append(random.choice(["", "return "]) + end)

        def does(env):
            if env["n"] <= 0:
                return last_does(env)
            for step in steps:
                given = step(env)
                if given is not self:
                    return given
            return end_does(env)
        f.does = does
        params = ", ".join(["n: int"] + [f"{name}: {kind}" for name, kind in f.params])
        return f"{f.name} = ({params}): {f.result} => {{\n" + "\n".join(lines) + "\n}\n"


def group(index):
    """The text of functions that call each other, and what runs them."""
    results = random.sample(RESULTS, random.choice([1, 1, 2]))
    functions = [Function(f"f{index}{chr(97 + i)}", random.choice(results))
                 for i in range(random.choice([1, 2, 2, 3, 4]))]
    text = "let rec " + "and ".join(Body(f, functions).make() for f in functions)
    lines, printed = [], []
    for f in functions:
        body = Body(f, functions)
        given = [body.value([("n", "int")], kind) for _, kind in f.params]
        args = ", ".join(["n"] + [text for text, _ in given])
        text += f"let run_{f.name} = (n: int) => Console.log(`{f.name} ${{{f.name}({args})}}`)\n"
        for n in (DEEP + random.randrange(50), random.randrange(1, 60)):
            lines.append(f"  run_{f.name}({n} + none)")
            result = called(f, [n] + [does({"n": n}) for _, does in given])
            printed.append(f"{f.name} {shown(f.result, result)}")
    return text, lines, printed


def program(seed, count):
    """A program of `count` groups, and what it prints."""
    random.seed(seed)
    texts, lines, printed = [], [], []
    for index in range(count):
        text, more, outputs = group(index)
        texts.append(text)
        lines += more
        printed += outputs
    # Only `main` knows how many arguments there are.
    source = (HEAD + "let callIt = (f: int => 'a, n: int): 'a => f(n)\n\n" + "\n".join(texts)
              + "\npub let main = (args: array<string>): result<unit, Error.t> => {\n"
              + "  let none = Array.length(args)\n" + "\n".join(lines) + "\n  Ok()\n}\n")
    return source, "".join(line + "\n" for line in printed)
