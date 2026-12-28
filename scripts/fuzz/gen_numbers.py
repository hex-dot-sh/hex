"""Random programs about numbers of every size, for scripts/fuzz/fuzz.py.

Each type from `i8` to `u128`, packed in records, tuples, variants, arrays,
options, generic functions and closures: a wrong size, offset or sign, or a
record taken apart into variables wrongly, shows as an output that differs.
Many values lie on the edges of their types, so overflow and its panic are
tried too.

Every piece of a program comes with a function that does the same in Python,
on `env`, a dict of the variables; the field `f` of the record `r` is the
entry "r.f" there.
"""
import operator
import random

# Bits, and whether it has a sign.
NUMBERS = {
    "i8": (8, True), "i16": (16, True), "i32": (32, True), "i64": (64, True), "i128": (128, True),
    "u8": (8, False), "u16": (16, False), "u32": (32, False), "u64": (64, False),
    "u128": (128, False), "int": (64, True)}
COMPARISONS = {"<": operator.lt, "<=": operator.le, "==": operator.eq, ">": operator.gt}


class Panic(Exception):
    pass


names = 0


def fresh(prefix):
    global names
    names += 1
    return f"{prefix}{names}"


def limits(t):
    bits, signed = NUMBERS[t]
    return (-(1 << bits - 1), (1 << bits - 1) - 1) if signed else (0, (1 << bits) - 1)


def fits(t, value):
    low, high = limits(t)
    if not low <= value <= high:
        raise Panic
    return value


def literal(t, value):
    suffix = "" if t == "int" else t
    if value >= 0:
        return f"{value}{suffix}"
    if value == limits(t)[0]:   # without its sign it does not fit
        return f"(-{-value - 1}{suffix} - 1{suffix})"
    return f"(-{-value}{suffix})"


def any_value(t):
    low, high = limits(t)
    return random.choice([
        low, high, 0, 1, random.randint(low, high), random.randint(low, high),
        random.randint(max(low, -9), 9), max(low, -1)])


def expression(t, variables, depth):
    """Its text, and what it gives in an env. `variables` are (name, type)."""
    chosen = random.random()
    if depth <= 0 or chosen < .3:
        suited = [name for name, held in variables if held == t]
        if suited and random.random() < .8:
            name = random.choice(suited)
            return name, lambda env: env[name]
        value = any_value(t)
        return literal(t, value), lambda env: value
    left, left_run = expression(t, variables, depth - 1)
    right, right_run = expression(t, variables, depth - 1)
    sign = random.choice(["+", "-", "*", "/", "%", "if", "call", "min"])
    if sign == "if":
        other = random.choice(list(NUMBERS))
        a, a_run = expression(other, variables, 0)
        b, b_run = expression(other, variables, 0)
        test = random.choice(["<", "<=", "==", ">"])
        return (f"(if {a} {test} {b} {{ {left} }} else {{ {right} }})",
                lambda env: (left_run if COMPARISONS[test](a_run(env), b_run(env))
                             else right_run)(env))
    if sign == "call":
        return f"pick({left}, {right})->fst", lambda env: (left_run(env), right_run(env))[0]
    if sign == "min":
        return f"larger({left}, {right})", lambda env: max(left_run(env), right_run(env))

    def run(env):
        a, b = left_run(env), right_run(env)
        if sign in "/%":
            if b == 0:
                raise Panic
            quotient = abs(a) // abs(b)     # Hex rounds towards zero
            quotient = quotient if (a < 0) == (b < 0) else -quotient
            return fits(t, quotient) if sign == "/" else a - quotient * b
        return fits(t, a + b if sign == "+" else a - b if sign == "-" else a * b)
    return f"({left} {sign} {right})", run


class Function:
    """A function of numbers, and of a `mut` record of the same numbers."""

    def __init__(self, i):
        self.i = i
        self.types = [random.choice(list(NUMBERS)) for _ in range(random.randint(2, 5))]
        self.fields = [f"f{i}x{k}" for k in range(len(self.types))]
        self.params = [(fresh("p"), t) for t in self.types]
        self.given, self.record = fresh("g"), fresh("r")
        self.variables = self.params + self.fields_of(self.given)
        self.lines, self.runs = [], []

        values = self.values(2)
        self.add(f"let mut {self.record}: r{i} = {self.record_text(values)}",
                 self.set_record(self.record, values))
        self.variables += self.fields_of(self.record)
        for _ in range(random.randint(2, 7)):
            self.add_statement()
        if random.random() < .7:
            self.set_given()
        self.results = self.values(1)

    def fields_of(self, name):
        return [(f"{name}.{field}", t) for field, t in zip(self.fields, self.types)]

    def values(self, depth):
        """An expression for each of the types."""
        return [expression(t, self.variables, depth) for t in self.types]

    def record_text(self, values):
        inside = ", ".join(f"{field}: {text}" for field, (text, _) in zip(self.fields, values))
        return f"{{{inside}}}"

    def set_record(self, name, values):
        def run(env):
            made = [value_run(env) for _, value_run in values]
            env.update({f"{name}.{field}": x for field, x in zip(self.fields, made)})
        return run

    def add(self, line, run):
        self.lines.append(line)
        self.runs.append(run)

    def add_statement(self):
        chosen, i = random.random(), random.randrange(len(self.types))
        t = self.types[i]
        value, value_run = expression(t, self.variables, 2)
        if chosen < .3:
            field = f"{self.record}.{self.fields[i]}"
            self.add(f"{field} = {value}", lambda env: env.update({field: value_run(env)}))
        elif chosen < .45:
            self.through_variant(t)
        elif chosen < .65:
            self.through_array(t)
        elif chosen < .8:
            self.through_tuple(t, value, value_run)
        else:
            self.copy_record(i, value, value_run)

    def through_variant(self, t):
        name = fresh("v")
        held = [(f"{name}q{k}", each) for k, each in enumerate(self.types)]
        values, variant = self.values(1), fresh("w")
        if random.random() < .5:
            made = f"N{self.i}({self.record_text(values)})"
            pattern = f"N{self.i}({self.record_text(held)})"
        else:
            made = f"T{self.i}({', '.join(text for text, _ in values)})"
            pattern = f"T{self.i}({', '.join(each for each, _ in held)})"
        body, body_run = expression(t, self.variables + held, 1)
        other, _ = expression(t, self.variables, 0)
        result = fresh("z")

        def run(env):
            inner = {each: value_run(env) for (each, _), (_, value_run) in zip(held, values)}
            env[result] = body_run({**env, **inner})
        self.add(f"let {variant}: w{self.i} = {made}\nlet {result}: {t} = switch {variant} {{\n"
                 f"| {pattern} => {body}\n| _ => {other}\n}}", run)
        self.variables.append((result, t))

    def through_array(self, t):
        """A closure that changes a variable for each element."""
        name = fresh("a")
        items = [expression(t, self.variables, 1) for _ in range(random.randint(1, 5))]
        result, element = fresh("z"), fresh("x")
        body, body_run = expression(t, [(element, t), (result, t)] + self.variables, 1)

        def run(env):
            values = [item_run(env) for _, item_run in items]
            env[result] = values[-1]
            for value in values:
                env[result] = body_run({**env, element: value})
        self.add(f"let {name}: array<{t}> = [{', '.join(text for text, _ in items)}]\n"
                 f"let mut {result}: {t} = {name}->Array.unsafeGet({len(items) - 1})\n"
                 f"{name}->Array.forEach({element} => {{ {result} = {body} }})", run)
        self.variables.append((result, t))

    def through_tuple(self, t, value, value_run):
        name, other_type = fresh("t"), random.choice(self.types)
        other, other_run = expression(other_type, self.variables, 1)
        first, second = fresh("z"), fresh("y")

        def run(env):
            env[first] = value_run(env)
            env[second] = other_run(env)
        self.add(f"let {name}: (option<{t}>, {other_type}) = (Some({value}), {other})\n"
                 f"let ({first}o, {second}) = {name}\n"
                 f"let {first}: {t} = {first}o->Option.getOr({literal(t, 1)})", run)
        self.variables += [(first, t), (second, other_type)]

    def copy_record(self, i, value, value_run):
        name, field = fresh("s"), self.fields[i]

        def run(env):
            for each in self.fields:
                env[f"{name}.{each}"] = env[f"{self.record}.{each}"]
            env[f"{name}.{field}"] = value_run(env)
        if random.random() < .5:
            self.add(f"let mut {name} = {{...{self.record}, {field}: {value}}}", run)
        else:
            self.add(f"let mut {name} = {self.record}\n{name}.{field} = {value}", run)
        self.variables += self.fields_of(name)

    def set_given(self):
        """Sets the `mut` parameter, once: it is no copy of what it is set to."""
        values, sometimes = self.values(1), random.random() < .4
        test, test_run = expression(self.types[0], self.variables, 0)
        limit = any_value(self.types[0])
        set_all = self.set_record(self.given, values)
        new = self.record_text(values)
        if sometimes:
            self.add(f"if {test} < {literal(self.types[0], limit)} {{ {self.given} = {new} }}",
                     lambda env: set_all(env) if test_run(env) < limit else None)
        elif random.random() < .5:
            self.add(f"{self.given} = {new}", set_all)
        else:
            self.add(f"let {self.given}q = {new}\n{self.given} = {self.given}q", set_all)

    def text(self):
        i, types = self.i, ", ".join(self.types)
        record = ", ".join(f"mut {field}: {t}" for field, t in zip(self.fields, self.types))
        params = ", ".join(f"{name}: {t}" for name, t in self.params)
        body = "\n".join(self.lines)
        results = ", ".join(text for text, _ in self.results)
        return f"""type r{i} = {{{record}}}
type w{i} = E{i} | T{i}({types}) | N{i}({{{record}}})
let f{i} = ({params}, mut {self.given}: r{i}): ({types}) => {{
{body}
({results})
}}
let show{i} = (r: result<({types}), Task.panic>): unit => switch r {{
| Ok(v) => Console.log(`{i} Ok(${{v}})`)
| Error(_) => Console.log("{i} panic")
}}"""

    def call(self):
        """A call with random numbers, and what it prints."""
        args = [any_value(t) if random.random() < .4 else random.randint(1, 9)
                for t in self.types]
        texts = [literal(t, x) for t, x in zip(self.types, args)]
        record = self.record_text([(text, None) for text in texts])
        env = {name: x for (name, _), x in zip(self.params, args)}
        env.update({name: x for (name, _), x in zip(self.fields_of(self.given), args)})
        try:
            for run in self.runs:
                run(env)
            printed = f"Ok(({', '.join(str(run(env)) for _, run in self.results)}))"
        except Panic:
            printed = "panic"
        i = self.i
        return (f"show{i}(Task.isolate(() => f{i}({', '.join(texts)}, {record})))",
                f"{i} {printed}")


def program(seed, size):
    """The source of a program with `size` functions, and what it prints."""
    global names
    random.seed(seed)
    names = 0
    functions, calls = [], []
    for i in range(size):
        functions.append(Function(i))
        calls += [functions[-1].call() for _ in range(8)]
    source = "\n".join(function.text() for function in functions)
    called = "\n".join(text for text, _ in calls)
    return f"""let pick = (a: 'a, b: 'b): ('a, 'b) => (a, b)
let fst = (p: ('a, 'b)): 'a => {{ let (a, _) = p
a }}
let larger = (a: 'a, b: 'a): 'a where 'a: Ord => if a > b {{ a }} else {{ b }}
{source}
pub let main = (_args: array<string>): result<unit, Error.t> => {{
{called}
Ok()
}}
""", "\n".join(printed for _, printed in calls) + "\n"
