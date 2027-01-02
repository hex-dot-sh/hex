"""Variables that are taken apart and set again, for scripts/fuzz/fuzz.py.

A `switch`, a `try` or a `let ... else` finds which constructor a `let mut`
or one of its fields holds, and the code after it sets that to another one: in
a branch, a loop, a function given to `Array.forEach`, or not at all. What is
released then, and what memory is used again, has to be that of the value held
at the time.

Each statement comes with a function that does the same in Python, on `env`,
the values of the variables by name. The values: a number, a text, a tuple for
an array and a record, and (index, payload) for every constructor, also those
of `option` and `result`.
"""
import random

WORDS = ["a", "word", "a text that is long enough for the heap", "and one more text on the heap"]
CTORS = {"option": ["None", "Some"], "result": ["Ok", "Error"]}


class Break(Exception):
    pass


class Continue(Exception):
    pass


class Return(Exception):
    pass


class Types:
    """The types of a program: names for the scalars and the variants, and
    tuples of a name and types for the others."""

    def __init__(self):
        self.variants = {}
        for i in range(random.choice([1, 2, 3])):
            known = list(self.variants)
            ctors = []
            for k in range(random.choice([2, 2, 3, 4])):
                payload = [self.any(1, known) for _ in range(random.choice([0, 1, 1, 2, 3, 6]))]
                ctors.append((f"{'ABCD'[k]}{i}", payload))
            self.variants[f"t{i}"] = ctors
        # Each field with its type, and whether it is `mut`.
        self.records = {}
        for i in range(random.choice([0, 1, 1, 2])):
            names = [*self.variants, *self.variants, *self.records]
            self.records[f"r{i}"] = [(f"f{i}{k}", self.any(1, names), random.random() < 0.7)
                                     for k in range(random.choice([1, 2, 2, 3]))]

    def any(self, depth, names=None):
        names = [*self.variants, *self.records] if names is None else names
        kinds = ["int", "string", "string", *names, *names]
        if depth:
            kinds += ["option", "result", "array", "tuple"]
        kind = random.choice(kinds)
        if kind == "tuple":
            return kind, self.any(depth - 1, names), self.any(depth - 1, names)
        if kind in ("option", "array"):
            return kind, self.any(depth - 1, names)
        if kind == "result":
            return kind, self.any(depth - 1, names), random.choice(["int", "string"])
        return kind

    def text(self, t):
        if isinstance(t, str):
            return t
        inner = ", ".join(map(self.text, t[1:]))
        return f"({inner})" if t[0] == "tuple" else f"{t[0]}<{inner}>"

    def ctors(self, t):
        """The constructors of `t`, each with the types it holds."""
        if t in self.variants:
            return self.variants[t]
        if t[0] == "option":
            return [("None", []), ("Some", [t[1]])]
        if t[0] == "result":
            return [("Ok", [t[1]]), ("Error", [t[2]])]
        return []

    def declared(self):
        for name, ctors in self.variants.items():
            shown = [ctor + (f"({', '.join(map(self.text, payload))})" if payload else "")
                     for ctor, payload in ctors]
            yield f"type {name} = {' | '.join(shown)}"
        for name, fields in self.records.items():
            shown = [f"{'mut ' if mut else ''}{field}: {self.text(t)}" for field, t, mut in fields]
            yield f"type {name} = {{{', '.join(shown)}}}"


class Program:
    def __init__(self, types):
        self.types, self.names, self.looks, self.lines = types, 0, {}, []

    def name(self, prefix="v"):
        self.names += 1
        return f"{prefix}{self.names}"

    # What a value looks like, by a function of the program for each type.

    def look(self, t):
        """The function that shows a value of `t`: its name, and the same in
        Python."""
        if t not in self.looks:
            name = f"look{len(self.looks)}"
            self.looks[t] = name, lambda value: self.shown(t, value)
            inner = [self.look(p) for _, payload in self.types.ctors(t) for p in payload]
            if t == "int":
                body = ["`${x}`"]
            elif t == "string":
                body = ["`'${x}'`"]
            elif t[0] == "array":
                body = [f"`[${{x->Array.map(v => {self.look(t[1])[0]}(v))->Array.join(\",\")}}]`"]
            elif t in self.types.records:
                shown = [f"${{{self.look(s)[0]}(x.{f})}}" for f, s, _ in self.types.records[t]]
                body = [f"`<{';'.join(shown)}>`"]
            elif t[0] == "tuple":
                body = ["{ let (a, b) = x",
                        f"`(${{{self.look(t[1])[0]}(a)}}|${{{self.look(t[2])[0]}(b)}})` }}"]
            else:
                body, inner = ["switch x {"], iter(inner)
                for ctor, payload in self.types.ctors(t):
                    names = [f"p{i}" for i in range(len(payload))]
                    shown = ",".join(f"${{{next(inner)[0]}({p})}}" for p in names)
                    given = f"({', '.join(names)})" if names else ""
                    body.append(f"| {ctor}{given} => `{ctor}({shown})`")
                body.append("}")
            self.lines += [f"let {name} = (x: {self.types.text(t)}): string => {body[0]}",
                           *body[1:]]
        return self.looks[t]

    def shown(self, t, value):
        if t == "int":
            return str(value)
        if t == "string":
            return f"'{value}'"
        if t[0] == "array":
            return f"[{','.join(self.shown(t[1], v) for v in value)}]"
        if t[0] == "tuple":
            return f"({'|'.join(self.shown(s, v) for s, v in zip(t[1:], value))})"
        if t in self.types.records:
            fields = zip(self.types.records[t], value)
            return f"<{';'.join(self.shown(s, v) for (_, s, _), v in fields)}>"
        ctor, payload = self.types.ctors(t)[value[0]]
        return f"{ctor}({','.join(self.shown(p, v) for p, v in zip(payload, value[1]))})"


class Function:
    """`(n: int, c: bool): result<string, int>`, with its own variables."""

    def __init__(self, program, name):
        self.program, self.types, self.name = program, program.types, name
        self.scope = [("n", "int", False)]
        self.loops, self.closures = 0, 0
        # `n` runs through a few values, so that each branch is taken.
        body, self.run = self.block(9, 3, own=False)
        ends = self.value("string", 1)
        self.end = ends[1]
        program.lines += [f"let {name} = (n: int, c: bool): result<string, int> => {{",
                          *body, f"Ok({ends[0]})", "}"]

    def call(self, n, c, out):
        env = {"n": n, "c": c, "out": out}
        try:
            self.run(env)
            return 0, (self.end(env),)
        except Return as result:
            return result.args[0]

    # Expressions: a text, and a function of `env`.

    def condition(self):
        kind = random.choice(["c", "not", "rest", "rest", "equal"])
        if kind == "c":
            return "c", lambda env: env["c"]
        if kind == "not":
            return "!c", lambda env: not env["c"]
        numbers = [name for name, t, _ in self.scope if t == "int"]
        a, m = random.choice(numbers), random.choice([2, 3])
        if kind == "rest":
            r = random.randrange(m)
            return f"{a} % {m} == {r}", lambda env: rest(env[a], m) == r
        t = random.choice([t for _, t, _ in self.scope if t[0] != "function"])
        (x, xs), (y, ys) = self.value(t, 0), self.value(t, 1)
        return f"({x}) == ({y})", lambda env: xs(env) == ys(env)

    def value(self, t, depth):
        known = [name for name, s, _ in self.scope if s == t]
        if known and random.random() < (0.35 if depth else 0.8):
            name = random.choice(known)
            return name, lambda env: env[name]
        if depth and random.random() < 0.5:
            ways = [self.spread, self.or_else, self.caught, self.called]
            for way in random.sample(ways, len(ways)):
                found = way(t, depth)
                if found:
                    return found
        if depth and random.random() < 0.05:
            found = self.chosen(t, depth)
            if found:
                return found
        if depth and random.random() < 0.12:
            (c, cs), (a, xs), (b, ys) = (self.condition(), self.value(t, depth - 1),
                                         self.value(t, depth - 1))
            return (f"(if {c} {{ {a} }} else {{ {b} }})",
                    lambda env: xs(env) if cs(env) else ys(env))
        if t == "int":
            k, (a, xs) = random.randrange(9), self.number()
            return f"({a} + {k}) % 1000", lambda env: rest(xs(env) + k, 1000)
        if t == "string":
            word, (a, xs) = random.choice(WORDS), self.number()
            return f"`{word} ${{{a}}}`", lambda env: f"{word} {xs(env)}"
        if t[0] == "array":
            items = [self.value(t[1], max(depth - 1, 0)) for _ in range(random.randrange(3))]
            return (f"[{', '.join(text for text, _ in items)}]",
                    lambda env: tuple(run(env) for _, run in items))
        if t[0] == "tuple":
            (a, xs), (b, ys) = (self.value(s, max(depth - 1, 0)) for s in t[1:])
            return f"({a}, {b})", lambda env: (xs(env), ys(env))
        if t in self.types.records:
            fields = self.types.records[t]
            items = [self.value(s, max(depth - 1, 0)) for _, s, _ in fields]
            given = ", ".join(f"{f}: {text}" for (f, _, _), (text, _) in zip(fields, items))
            return f"{{{given}}}", lambda env: tuple(run(env) for _, run in items)
        ctors = self.types.ctors(t)
        i = random.randrange(len(ctors))
        items = [self.value(p, max(depth - 1, 0)) for p in ctors[i][1]]
        given = f"({', '.join(text for text, _ in items)})" if items else ""
        return ctors[i][0] + given, lambda env: (i, tuple(run(env) for _, run in items))

    def known(self, t):
        """A variable of the type `t`, or None."""
        names = [name for name, s, _ in self.scope if s == t]
        return random.choice(names) if names else None

    def spread(self, t, depth):
        name = self.known(t)
        if t not in self.types.records or not name:
            return None
        i, (field, s, _) = random.choice(list(enumerate(self.types.records[t])))
        value, run = self.value(s, depth - 1)
        return (f"{{...{name}, {field}: {value}}}",
                lambda env: (*env[name][:i], run(env), *env[name][i + 1:]))

    def or_else(self, t, depth):
        name = self.known(("option", t))
        if not name:
            return None
        value, run = self.value(t, depth - 1)
        return (f"({name} ?? {value})",
                lambda env: env[name][1][0] if env[name][0] else run(env))

    def caught(self, t, depth):
        error = random.choice(["int", "string"])
        name = self.known(("result", t, error))
        if not name:
            return None
        got = self.program.name()
        self.scope.append((got, error, False))
        value, run = self.value(t, depth - 1)
        self.scope.remove((got, error, False))

        def do(env):
            kind, (held,) = env[name]
            if kind == 0:
                return held
            env[got] = held
            return run(env)
        return f"(try {name} catch {{ | {got} => {value} }})", do

    def called(self, t, depth):
        name = self.known(("function", t))
        return (f"{name}()", lambda env: env[name]()) if name else None

    def chosen(self, t, depth):
        """A `switch` that gives a value."""
        names = [(name, s) for name, s, _ in self.scope if self.types.ctors(s)]
        if not names:
            return None
        name, s = random.choice(names)
        ctors, cases = self.types.ctors(s), []
        for i in random.sample(range(len(ctors)), len(ctors)):
            text, matches, bound = self.whole(ctors, i)
            self.scope += bound
            cases.append((text, matches, *self.value(t, depth - 1)))
            del self.scope[len(self.scope) - len(bound):]

        def do(env):
            held = env[name]
            return next(run(env) for _, matches, _, run in cases if matches(env, held))
        lines = " ".join(f"| {text} => {value}" for text, _, value, _ in cases)
        return f"(switch {name} {{ {lines} }})", do

    def number(self):
        name = random.choice([name for name, t, _ in self.scope if t == "int"])
        return name, lambda env: env[name]

    # Patterns: a text, a function that says whether it matches and sets its
    # names, and those with their types.

    def pattern(self, t, depth):
        kind = random.random()
        ctors = self.types.ctors(t)
        if depth and ctors and kind < 0.75:
            i = random.randrange(len(ctors))
            return self.constructor(ctors, i, depth)
        if kind < 0.9:
            name = self.program.name()

            def bind(env, value):
                env[name] = value
                return True
            return name, bind, [(name, t, False)]
        return "_", lambda env, value: True, []

    def constructor(self, ctors, i, depth):
        ctor, payload = ctors[i]
        parts = [self.pattern(p, depth - 1) for p in payload]
        given = f"({', '.join(text for text, _, _ in parts)})" if parts else ""

        def matches(env, value):
            return value[0] == i and all(m(env, v) for (_, m, _), v in zip(parts, value[1]))
        return ctor + given, matches, [name for _, _, names in parts for name in names]

    # Statements: lines, and what they do to `env`.

    def block(self, count, depth, own=True):
        kept, lines, runs = len(self.scope), [], []
        for _ in range(random.randint(1, count)):
            text, run = self.statement(depth)
            lines += text
            runs.append(run)
        if own:
            del self.scope[kept:]

        def do(env):
            for run in runs:
                run(env)
        return lines, do

    def places(self):
        """What can be set: each as its text, its type, and what reads it and
        sets it in `env`."""
        for name, t, mut in self.scope:
            if not mut:
                continue

            def get(env, name=name):
                return env[name]

            def put(env, value, name=name):
                env[name] = value
            yield name, t, get, put
            for i, (field, s, mut) in enumerate(self.types.records.get(t, [])):
                def part(env, get=get, i=i):
                    return get(env)[i]

                def put_part(env, value, get=get, put=put, i=i):
                    old = get(env)
                    put(env, (*old[:i], value, *old[i + 1:]))
                if mut:
                    yield f"{name}.{field}", s, part, put_part

    def statement(self, depth):
        muts = sum(mut for _, _, mut in self.scope)
        types = [t for _, t, _, _ in self.places()]
        apart = any(self.types.ctors(t) for t in types)
        kinds = ["let", "mut"] if muts < 3 else ["let", "keep"]
        if muts:
            kinds += ["show", "show", "set", "set", "set"]
        if any(t[0] == "array" for t in types):
            kinds += ["push"]
        if depth:
            kinds += ["if", "if", "for", "each", "function", "closure"]
            kinds += ["switch", "switch", "switch"] if apart else []
            kinds += ["else"] if apart and (self.loops or not self.closures) else []
            if not self.closures and any(t[0] == "result" and t[2] == "int" for t in types):
                kinds += ["try"]
        elif self.loops:
            kinds += ["leave"]
        kind = random.choice(kinds)
        return getattr(self, f"do_{kind}")(depth)

    def pick(self, fits):
        return random.choice([place for place in self.places() if fits(place[1])])

    def fitting(self):
        """A type that goes with that of a variable there is: a part of it, or
        one that holds it."""
        t = random.choice([t for _, t, _ in self.scope])
        parts = [t, *t[1:]] if isinstance(t, tuple) else [t]
        if t[0] != "function":
            parts += [("option", t), ("array", t), ("result", t, "int")]
        return random.choice(parts)

    def do_let(self, depth, mut=False):
        t = self.types.any(1)
        if mut and random.random() < 0.6:
            t = random.choice([*self.types.variants, *self.types.records, ("option", "string"),
                               ("array", self.types.any(0)), ("result", self.types.any(0), "int")])
        elif random.random() < 0.6:
            t = self.fitting()
        if t[0] == "function":
            return self.do_closure(depth)
        (text, run), name = self.value(t, 2), self.program.name()
        self.scope.append((name, t, mut))

        def do(env):
            env[name] = run(env)
        return [f"let {'mut ' if mut else ''}{name}: {self.types.text(t)} = {text}"], do

    def do_closure(self, depth):
        """A function that is kept, and takes with it what it names: nothing
        that is `mut`, which would be refused."""
        t = self.types.any(1) if random.random() < 0.5 else self.fitting()
        t = t[1] if t[0] == "function" else t
        name = self.program.name("g")
        scope, self.scope = self.scope, [v for v in self.scope if not v[2]]
        text, run = self.value(t, 2)
        self.scope = scope
        self.scope.append((name, ("function", t), False))

        def do(env):
            held = dict(env)
            env[name] = lambda: run(held)
        return [f"let {name} = (): {self.types.text(t)} => {text}"], do

    def do_mut(self, depth):
        return self.do_let(depth, True)

    def do_keep(self, depth):
        """The old value lives on under another name."""
        (old, t, get, _), name = self.pick(lambda t: True), self.program.name()
        self.scope.append((name, t, False))

        def do(env):
            env[name] = get(env)
        return [f"let {name} = {old}"], do

    def do_show(self, depth):
        name, t, get, _ = self.pick(lambda t: True)
        look, shown = self.program.look(t)
        return [f"Console.log({look}({name}))"], lambda env: env["out"].append(shown(get(env)))

    def do_set(self, depth):
        name, t, _, put = self.pick(lambda t: True)
        text, run = self.value(t, 2)

        def do(env):
            put(env, run(env))
        return [f"{name} = {text}"], do

    def do_push(self, depth):
        name, t, get, put = self.pick(lambda t: t[0] == "array")
        text, run = self.value(t[1], 1)

        def do(env):
            value = run(env)
            put(env, (*get(env), value)[-40:])
        # An array that doubles in a loop would not end.
        return [f"{name}->Array.push({text})",
                f"if Array.length({name}) > 40 {{ {name} = {name}->Array.slice(1, 41) }}"], do

    def do_if(self, depth):
        c, cs = self.condition()
        then, first = self.block(3, depth - 1)
        if random.random() < 0.5:
            return [f"if {c} {{", *then, "}"], lambda env: first(env) if cs(env) else None
        other, second = self.block(3, depth - 1)
        return ([f"if {c} {{", *then, "} else {", *other, "}"],
                lambda env: first(env) if cs(env) else second(env))

    def looped(self, depth):
        self.loops += 1
        lines, run = self.block(4, depth - 1)
        self.loops -= 1

        def round_(env):
            try:
                run(env)
            except Continue:
                pass
        return lines, round_

    def do_for(self, depth):
        name, times = self.program.name("i"), random.randint(0, 3)
        self.scope.append((name, "int", False))
        lines, run = self.looped(depth)
        self.scope.remove((name, "int", False))

        def do(env):
            try:
                for i in range(1, times + 1):
                    env[name] = i
                    run(env)
            except Break:
                pass
        return [f"for {name} in 1 to {times} {{", *lines, "}"], do

    def do_each(self, depth):
        """A loop over the elements of an array, or a `while`."""
        if random.random() < 0.4:
            name, times = self.program.name("w"), random.randint(1, 3)
            lines, run = self.looped(depth)

            def do(env):
                try:
                    for _ in range(times):
                        run(env)
                except Break:
                    pass
            return [f"let mut {name} = 0", f"while {name} < {times} {{", f"{name} = {name} + 1",
                    *lines, "}"], do
        t = self.types.any(1)
        (text, items), name = self.value(("array", t), 2), self.program.name()
        self.scope.append((name, t, False))
        lines, run = self.looped(depth)
        self.scope.remove((name, t, False))
        array = self.program.name()

        def do(env):
            try:
                for item in items(env):
                    env[name] = item
                    run(env)
            except Break:
                pass
        return [f"let {array}: array<{self.types.text(t)}> = {text}",
                f"for {name} in {array} {{", *lines, "}"], do

    def do_function(self, depth):
        """A loop whose body is a function, which changes the variables of the
        function around it."""
        t = self.types.any(1)
        (text, items), name, array = (self.value(("array", t), 2), self.program.name(),
                                      self.program.name())
        kept, self.loops = self.loops, 0
        self.closures += 1
        self.scope.append((name, t, False))
        lines, run = self.block(3, depth - 1)
        self.scope.remove((name, t, False))
        self.closures -= 1
        self.loops = kept

        def do(env):
            for item in items(env):
                env[name] = item
                run(env)
        return [f"let {array}: array<{self.types.text(t)}> = {text}",
                f"{array}->Array.forEach({name} => {{", *lines, "()", "})"], do

    def do_leave(self, depth):
        c, cs = self.condition()
        word, error = random.choice([("break", Break), ("continue", Continue)])

        def do(env):
            if cs(env):
                raise error
        return [f"if {c} {{ {word} }}"], do

    def do_switch(self, depth):
        name, t, value, _ = self.pick(self.types.ctors)
        if random.random() < 0.15:
            name, value = self.value(t, 1)
        cases, ctors = [], self.types.ctors(t)
        order = random.sample(range(len(ctors)), len(ctors))
        for i in order:
            guards = [True, False] if random.random() < 0.2 else [False]
            for guarded in guards:
                text, matches, names = self.constructor(ctors, i, 2 if guarded else 1)
                if not guarded:
                    # Every value of this constructor.
                    text, matches, names = self.whole(ctors, i)
                kept = len(self.scope)
                self.scope += names
                c, cs = self.condition() if guarded else ("", lambda env: True)
                lines, run = self.block(4, depth - 1)
                del self.scope[kept:]
                cases.append((text + (f" if {c}" if guarded else ""), matches, cs, lines, run))
        if len(cases) > 1 and random.random() < 0.3:
            lines, run = self.block(3, depth - 1)
            cases[-1] = "_", lambda env, value: True, lambda env: True, lines, run

        def do(env):
            held = value(env)
            for _, matches, cs, _, run in cases:
                if matches(env, held) and cs(env):
                    return run(env)
            raise AssertionError("no case")
        lines = [f"switch {name} {{"]
        for text, _, _, body, _ in cases:
            lines += [f"| {text} => {{", *body, "}"]
        return [*lines, "}"], do

    def whole(self, ctors, i):
        ctor, payload = ctors[i]
        names = [self.program.name() if random.random() < 0.8 else "_" for _ in payload]
        given = f"({', '.join(names)})" if names else ""

        def matches(env, value):
            if value[0] != i:
                return False
            env.update(zip(names, value[1]))
            return True
        bound = [(name, t, False) for name, t in zip(names, payload) if name != "_"]
        return ctor + given, matches, bound

    def do_else(self, depth):
        name, t, get, _ = self.pick(self.types.ctors)
        ctors = self.types.ctors(t)
        text, matches, names = self.constructor(ctors, random.randrange(len(ctors)), 2)
        if self.loops and (self.closures or random.random() < 0.6):
            word, error = random.choice([("break", Break), ("continue", Continue)])
            left, leave = word, lambda env: error()
        else:
            given, value = self.value("string", 1)
            left, leave = f"return Ok({given})", lambda env: Return((0, (value(env),)))
        self.scope += names

        def do(env):
            if not matches(env, get(env)):
                raise leave(env)
        return [f"let {text} = {name} else {{", left, "}"], do

    def do_try(self, depth):
        name, t, get, _ = self.pick(lambda t: t[0] == "result" and t[2] == "int")
        got = self.program.name()
        self.scope.append((got, t[1], False))

        def do(env):
            held = get(env)
            if held[0] == 1:
                raise Return(held)
            env[got] = held[1][0]
        return [f"let {got} = try {name}"], do


def rest(a, m):
    """`a % m`, with the sign of `a`."""
    return a - m * int(a / m)


def program(seed, count):
    random.seed(seed)
    types = Types()
    whole = Program(types)
    functions = [Function(whole, f"f{i}") for i in range(count)]
    ends, shown = whole.look(("result", "string", "int"))
    out, main = [], ["pub let main = (_args: array<string>): result<unit, Error.t> => {"]
    for function in functions:
        main += [f"for n in 1 to 4 {{", f"Console.log({ends}({function.name}(n, true)))",
                 f"Console.log({ends}({function.name}(n, false)))", "}"]
        for n in range(1, 5):
            for c in (True, False):
                out.append(shown(function.call(n, c, out)))
    source = [*types.declared(), *whole.lines, *main, "Ok()", "}", ""]
    return "\n".join(source), "\n".join(out) + "\n"


if __name__ == "__main__":
    import sys
    source, expected = program(int(sys.argv[1]), 3)
    print(source)
    print(expected, file=sys.stderr)
