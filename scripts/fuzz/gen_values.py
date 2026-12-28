"""Random programs about values that share memory, for scripts/fuzz/fuzz.py.

Nested records, variants, arrays, maps, options and tuples are read, copied
and changed in place, through closures, callbacks, `Shared`, `Arena.scope`,
`Task.map` and `Task.isolate` with panics. In Hex a value never changes under
another name; reference counts and copy-on-write may only make that faster.

Every piece of a program comes with a function that does the same in Python,
on values that cannot change: a tuple for a record, an array, a tuple and a
map (its entries), `()` and `(x,)` for an option, `("Pair", a, b)` for a
constructor. Running those functions gives the output to expect.

With `tasks`, the same first values are given to eight tasks at once, which
change their own copies again and again and must all see the same.
"""
import random
import sys
from typing import Callable, NamedTuple

INT, STR = "int", "string"
# Records: r0 and r1 hold each other's objects, r2 only numbers. v is a variant.
R0, R1, R2, V = "r0", "r1", "r2", "v"


def array(t): return ("array", t)
def option(t): return ("option", t)
def pair(a, b): return ("tuple", a, b)
def map_of(t): return ("map", t)
def shared(t): return ("shared", t)
def is_shared(t): return t[0] == "shared"


FIELDS = {
    R0: [("a", INT), ("s", STR), ("xs", array(STR))],
    R1: [("r", R0), ("o", option(R1)), ("ys", array(R0)), ("t", pair(STR, array(STR)))],
    R2: [("p", INT), ("q", INT)],
}
NODE = [("nv", STR), ("kids", array(V)), ("nr", R0)]
DECLARATIONS = """type r2 = {mut p: int, mut q: int}
type rec r0 = {mut a: int, mut s: string, mut xs: array<string>}
type rec r1 = {mut r: r0, mut o: option<r1>, mut ys: array<r0>, mut t: (string, array<string>)}
type rec v = Leaf | One(string) | Pair(v, v) | Node({mut nv: string, mut kids: array<v>, mut nr: r0})
"""

# A type more than once is chosen more often.
TYPES = [
    INT, STR, STR, R0, R0, R1, V, V, array(STR), array(R0), array(V), array(array(STR)),
    option(STR), option(R0), option(V), pair(STR, array(STR)), pair(R0, V), map_of(array(STR)),
    map_of(R0), option(array(STR)), option(option(STR)), array(INT), R2, R2, pair(INT, INT),
    pair(INT, INT), array(R2), option(R2), pair(R2, INT)]
RESULTS = [
    INT, STR, R0, R1, V, array(STR), array(R0), array(V), option(R0), R2, pair(INT, INT)]
CALLBACKS = [None, STR, R0, V, array(STR), INT, R2]
STARTS = [R0, R1, V, array(STR), array(R0), array(V), R2, R2, pair(INT, INT)]
TASK_STARTS = [
    R0, R1, R1, V, V, array(STR), array(R0), array(V), map_of(array(STR)), option(R1)]
CHANGED = [
    STR, STR, R0, R0, R1, V, array(STR), array(R0), array(V), option(R1), option(R0), INT, R2, R2,
    R2, pair(INT, INT), pair(INT, INT), array(R2), pair(STR, array(STR)), map_of(R0),
    map_of(array(STR)), option(STR)]
WORDS = ["ab", "longer words here", "q", "another long string", "zz9", "mid size str"]


def type_text(t):
    if isinstance(t, str):
        return t
    kind, *parts = t
    inside = ", ".join(type_text(part) for part in parts)
    return {
        "array": f"array<{inside}>",
        "option": f"option<{inside}>",
        "map": f"Map.t<string, {inside}>",
        "shared": f"Shared.t<{inside}>",
        "tuple": f"({inside})",
    }[kind]


def shown(t, value, top=False):
    """What `${value}` gives in Hex."""
    if t == INT:
        return str(value)
    if t == STR:
        return value if top else f'"{value}"'
    if t in FIELDS:
        return "{" + fields_shown(FIELDS[t], value) + "}"
    if t == V:
        name, *held = value
        if name == "Leaf":
            return name
        if name == "Node":
            return "Node({" + fields_shown(NODE, held[0]) + "})"
        return f"{name}(" + ", ".join(shown(STR if name == "One" else V, x) for x in held) + ")"
    kind, *parts = t
    if kind == "array":
        return "[" + ", ".join(shown(parts[0], x) for x in value) + "]"
    if kind == "option":
        return f"Some({shown(parts[0], value[0])})" if value else "None"
    if kind == "tuple":
        return "(" + ", ".join(shown(p, x) for p, x in zip(parts, value)) + ")"
    entries = ", ".join(f'("{key}", {shown(parts[0], x)})' for key, x in value)
    return f"Map.fromEntries([{entries}])"


def fields_shown(fields, values):
    return ", ".join(f"{name}: {shown(t, x)}" for (name, t), x in zip(fields, values))


# The program as Python runs it.

class Panic(Exception):
    pass


class Break(Exception):
    pass


class Continue(Exception):
    pass


class Return(Exception):
    def __init__(self, value):
        self.value = value


class TooBig(Exception):
    """The program runs too long, or makes values too large, to be worth it."""


class Env:
    """The variables in reach. Each is a cell that inner blocks share."""

    def __init__(self, cells=None):
        self.cells = cells or {}

    def __getitem__(self, name):
        return self.cells[name][0]

    def set(self, name, value):
        self.cells[name][0] = value

    def declare(self, name, value):
        self.cells[name] = [value]

    def inner(self, **declared):
        """Of a block inside this one, which sees and changes these."""
        env = Env(dict(self.cells))
        for name, value in declared.items():
            env.declare(name, value)
        return env

    def copy(self, **declared):
        """Of a closure that runs later: it keeps the values of now."""
        env = Env({name: [cell[0]] for name, cell in self.cells.items()})
        for name, value in declared.items():
            env.declare(name, value)
        return env


steps = 0


def step():
    global steps
    steps += 1
    if steps > 6000:
        raise TooBig


def small(value):
    """`value`, unless it is too large."""
    seen, todo = 0, [value]
    while todo:
        x = todo.pop()
        seen += 1
        if seen > 400 or isinstance(x, str) and len(x) > 400:
            raise TooBig
        if isinstance(x, tuple):
            todo.extend(x)
    return value


# The program as text. An expression is its text and what it gives in an Env;
# a statement is its text and what it does to an Env.

class Variable(NamedTuple):
    name: str
    type: object
    mutable: bool


class Function(NamedTuple):
    name: str
    params: list
    result: object
    callback: object
    run: Callable
    text: str


class Scope:
    """What the code at one place can use."""

    def __init__(self, functions, variables=(), result=None):
        self.functions = functions
        self.variables = list(variables)
        self.closures = []          # (name, type of its result)
        self.result = result        # what `return` gives here, if it can
        self.loop = False           # `break` and `continue` can be used
        self.isolated = False       # a panic is caught
        self.frozen = frozenset()   # variables a statement is changing
        self.depth = 0

    def inner(self, **changes):
        scope = Scope(self.functions, self.variables, self.result)
        scope.closures = list(self.closures)
        scope.loop, scope.isolated = self.loop, self.isolated
        scope.frozen, scope.depth = self.frozen, self.depth + 1
        for name, value in changes.items():
            setattr(scope, name, value)
        return scope

    def block(self):
        """Of a function that runs on the spot: no `return` or `break` out."""
        return self.inner(loop=False, result=None)

    def later(self):
        """Of a closure that may run later: it cannot change what is outside."""
        fixed = [Variable(v.name, v.type, False) for v in self.variables]
        return self.inner(variables=fixed, loop=False, result=None)

    def changing(self, place):
        return self.inner(frozen=self.frozen | {place.root})

    def add(self, name, t, mutable=False):
        self.variables.append(Variable(name, t, mutable))

    def can_change(self, variable):
        return variable.mutable and variable.name not in self.frozen


names = 0


def fresh(prefix="x"):
    global names
    names += 1
    return f"{prefix}{names}"


class Place(NamedTuple):
    """A variable, or a field inside one."""
    text: str
    get: Callable
    set: Callable
    root: str


def places(scope, t, mutable=False):
    found = []

    def visit(place, place_type, depth, can_change):
        if place_type == t and (can_change or not mutable):
            found.append(place)
        if depth > 0 and place_type in FIELDS:
            for i, (name, field_type) in enumerate(FIELDS[place_type]):
                visit(field_of(place, i, name), field_type, depth - 1, can_change)

    for variable in scope.variables:
        if not is_shared(variable.type):
            visit(place_of(variable.name), variable.type, 3, scope.can_change(variable))
    return found


def place_of(name):
    return Place(name, lambda env: env[name], lambda env, value: env.set(name, value), name)


def field_of(place, i, name):
    def change(env, value):
        place.set(env, replaced(place.get(env), i, value))
    return Place(f"{place.text}.{name}", lambda env: place.get(env)[i], change, place.root)


def replaced(items, i, value):
    return items[:i] + (value,) + items[i + 1:]


def any_place(scope, types, wrap, mutable=False):
    """The places of `wrap(t)` for each `t`, with that `t`."""
    return [(place, t) for t in types for place in places(scope, wrap(t), mutable)]


def expression(scope, t, depth):
    chosen = random.random()
    direct = places(scope, t)
    if direct and chosen < (.75 if depth <= 0 else .33):
        place = random.choice(direct)
        return place.text, place.get
    if depth > 0:
        chosen = random.random()
        for limit, make in ANY_TYPE:
            if chosen < limit:
                made = make(scope, t, depth)
                if made:
                    return made
    if t in FIELDS:
        return record(scope, t, depth)
    return NEW[t if isinstance(t, str) else t[0]](scope, t, depth)


# Expressions of any type. Each gives None when nothing in reach suits it.

def if_else(scope, t, depth):
    test, holds = condition(scope)
    yes, yes_run = expression(scope, t, depth - 1)
    no, no_run = expression(scope, t, depth - 1)
    return (f"(if {test} {{ {yes} }} else {{ {no} }})",
            lambda env: yes_run(env) if holds(env) else no_run(env))


def switch_option(scope, t, depth):
    options = any_place(scope, (STR, R0, V, array(STR)), option)
    if not options:
        return None
    place, held = random.choice(options)
    name = fresh("m")
    some_scope = scope.inner()
    some_scope.add(name, held)
    some, some_run = expression(some_scope, t, depth - 1)
    none, none_run = expression(scope, t, depth - 1)

    def run(env):
        value = place.get(env)
        return some_run(env.inner(**{name: value[0]})) if value else none_run(env)
    return f"(switch {place.text} {{\n| Some({name}) => {some}\n| None => {none}\n}})", run


def switch_variant(scope, t, depth):
    variants = places(scope, V)
    if not variants:
        return None
    place = random.choice(variants)
    text, kids, held, left, right = [fresh("m") for _ in range(5)]
    one, two, node = scope.inner(), scope.inner(), scope.inner()
    one.add(text, STR)
    two.add(left, V)
    two.add(right, V)
    node.add(text, STR)
    node.add(kids, array(V))
    node.add(held, R0)
    one_text, one_run = expression(one, t, depth - 1)
    two_text, two_run = expression(two, t, depth - 1)
    node_text, node_run = expression(node, t, depth - 1)
    leaf_text, leaf_run = expression(scope, t, 0)

    def run(env):
        name, *parts = place.get(env)
        if name == "Leaf":
            return leaf_run(env)
        if name == "One":
            return one_run(env.inner(**{text: parts[0]}))
        if name == "Pair":
            return two_run(env.inner(**{left: parts[0], right: parts[1]}))
        return node_run(env.inner(**dict(zip((text, kids, held), parts[0]))))
    return (f"(switch {place.text} {{\n| Leaf => {leaf_text}\n| One({text}) => {one_text}\n"
            f"| Pair({left}, {right}) => {two_text}\n"
            f"| Node({{nv: {text}, kids: {kids}, nr: {held}}}) => {node_text}\n}})", run)


def block_value(scope, t, depth):
    if scope.depth >= 4:
        return None
    inner = scope.block()
    body, body_run = block(inner, random.randint(1, 2), depth - 1)
    last, last_run = expression(inner, t, depth - 1)

    def run(env):
        env = env.inner()
        body_run(env)
        return last_run(env)
    return f"{{\n{body}\n{last}\n}}", run


def call_result(scope, t, depth):
    suited = [function for function in scope.functions if function.result == t]
    return call(scope, random.choice(suited), depth) if suited else None


def closure_result(scope, t, depth):
    suited = [name for name, result in scope.closures if result == t]
    if not suited:
        return None
    name = random.choice(suited)
    return f"{name}()", lambda env: env[name]()


def array_element(scope, t, depth):
    arrays = places(scope, array(t))
    if not arrays:
        return None
    place, at = random.choice(arrays), random.randint(-2, 3)
    other, other_run = expression(scope, t, depth - 1)

    def run(env):
        items, default = place.get(env), other_run(env)
        i = at if at >= 0 else at + len(items)
        return items[i] if 0 <= i < len(items) else default
    return f"{place.text}->Array.at({at})->Option.getOr({other})", run


def map_element(scope, t, depth):
    maps = places(scope, map_of(t))
    if not maps:
        return None
    place, key = random.choice(maps), random.choice("abc")
    other, other_run = expression(scope, t, depth - 1)

    def run(env):
        entries, default = dict(place.get(env)), other_run(env)
        return entries.get(key, default)
    return f'{place.text}->Map.get("{key}")->Option.getOr({other})', run


def shared_value(scope, t, depth):
    suited = [v.name for v in scope.variables if v.type == shared(t)]
    if not suited:
        return None
    name = random.choice(suited)
    return f"{name}->Shared.get", lambda env: env[name][0]


def arena_or_task(scope, t, depth):
    if scope.depth >= 4:
        return None
    inner = scope.later()
    if random.random() < .5:
        body, run = expression(inner, t, depth - 1)
        return f"Arena.scope(() => {braced(body)})", run
    # Two tasks run the body, in any order: it may read a `Shared` from
    # outside, through a closure, but not change it.
    inner.variables = [v for v in inner.variables if not is_shared(v.type)]
    name = fresh("p")
    inner.add(name, t)
    body, body_run = expression(inner, t, depth - 1)
    given, given_run = expression(scope, t, 0)

    def run(env):
        value = given_run(env)
        return body_run(env.copy(**{name: value}))
    return f"Task.map([{given}, {given}], {name} => {braced(body)})->Array.unsafeGet(1)", run


ANY_TYPE = [
    (.08, if_else), (.16, switch_option), (.24, switch_variant), (.34, block_value),
    (.46, call_result), (.52, closure_result), (.60, array_element), (.64, map_element),
    (.69, shared_value), (.73, arena_or_task)]


# Expressions of one type.

def new_int(scope, t, depth):
    if random.random() < .5:
        value = random.randint(0, 9)
        return str(value), lambda env: value
    number, number_run = "3", lambda env: 3
    if random.random() < .5:
        number, number_run = expression(scope, INT, 0)
    elif depth > 0:
        number, number_run = expression(scope, INT, depth - 1)
    arrays = any_place(scope, (STR, R0, V, INT), array)
    if arrays and random.random() < .7:
        place, _ = random.choice(arrays)
        return f"({place.text}->Array.length + 1)", lambda env: len(place.get(env)) + 1
    return f"(({number} + 7) % 10)", lambda env: (number_run(env) + 7) % 10


def new_string(scope, t, depth):
    word, chosen = random.choice(WORDS), random.random()
    if chosen < .25:
        return f'"{word}"', lambda env: word
    ints, strings = places(scope, INT), places(scope, STR)
    if ints and chosen < .6:
        place = random.choice(ints)
        return f"`{word}${{{place.text}}}`", lambda env: word + str(place.get(env))
    if strings:
        place = random.choice(strings)
        return f"`{word[0]}${{{place.text}}}`", lambda env: word[0] + place.get(env)
    return f"`{word}${{1}}`", lambda env: word + "1"


def fields(scope, wanted, depth):
    made = [expression(scope, t, depth - 1) for _, t in wanted]
    text = ", ".join(f"{name}: {value}" for (name, _), (value, _) in zip(wanted, made))
    return f"{{{text}}}", lambda env: tuple([run(env) for _, run in made])


def record(scope, t, depth):
    others = places(scope, t)
    if others and random.random() < .4:
        place = random.choice(others)
        i = random.randrange(len(FIELDS[t]))
        name, field_type = FIELDS[t][i]
        value, value_run = expression(scope, field_type, depth - 1)
        return (f"{{...{place.text}, {name}: {value}}}",
                lambda env: replaced(place.get(env), i, value_run(env)))
    return fields(scope, FIELDS[t], depth)


def new_variant(scope, t, depth):
    chosen = random.random()
    if depth <= 0 or chosen < .2:
        if random.random() < .5:
            return "Leaf", lambda env: ("Leaf",)
        text, text_run = expression(scope, STR, 0)
        return f"One({text})", lambda env: ("One", text_run(env))
    if chosen < .6:
        left, left_run = expression(scope, V, depth - 1)
        right, right_run = expression(scope, V, depth - 1)
        return f"Pair({left}, {right})", lambda env: ("Pair", left_run(env), right_run(env))
    node, node_run = fields(scope, NODE, depth)
    return f"Node({node})", lambda env: ("Node", node_run(env))


def new_array(scope, t, depth):
    same, chosen = places(scope, t), random.random()
    if same and chosen < .38:
        place = random.choice(same)
        if chosen < .2:
            more, more_run = expression(scope, t, depth - 1)
            return (f"Array.concat({place.text}, {more})",
                    lambda env: place.get(env) + more_run(env))
        if chosen < .3:
            start = random.randint(0, 2)
            return (f"{place.text}->Array.slice({start}, {start + 2})",
                    lambda env: place.get(env)[start:start + 2])
        return f"{place.text}->Array.toReversed", lambda env: place.get(env)[::-1]
    arrays = any_place(scope, (STR, R0, V, R2), array)
    if arrays and depth > 0 and chosen < .55:
        place, element = random.choice(arrays)
        name = fresh("m")
        inner = scope.block()
        inner.add(name, element)
        body, body_run = expression(inner, t[1], depth - 1)

        def run(env):
            made = []
            for x in place.get(env):
                step()
                made.append(body_run(env.inner(**{name: x})))
            return tuple(made)
        return f"{place.text}->Array.map({name} => {braced(body)})", run
    size = random.randint(0, 3 if depth > 0 else 1)
    items = [expression(scope, t[1], depth - 1) for _ in range(size)]
    return ("[" + ", ".join(text for text, _ in items) + "]",
            lambda env: tuple([run(env) for _, run in items]))


def new_option(scope, t, depth):
    if random.random() < .25:
        return "None", lambda env: ()
    held, held_run = expression(scope, t[1], depth - 1)
    return f"Some({held})", lambda env: (held_run(env),)


def new_tuple(scope, t, depth):
    parts = [expression(scope, part, depth - 1) for part in t[1:]]
    return ("(" + ", ".join(text for text, _ in parts) + ")",
            lambda env: tuple([run(env) for _, run in parts]))


def new_map(scope, t, depth):
    keys = random.sample("abc", random.randint(0, 2))
    held = [expression(scope, t[1], depth - 1) for _ in keys]
    entries = ", ".join(f'("{key}", {text})' for key, (text, _) in zip(keys, held))
    return (f"Map.fromEntries([{entries}])",
            lambda env: tuple([(key, run(env)) for key, (_, run) in zip(keys, held)]))


NEW = {INT: new_int, STR: new_string, V: new_variant, "array": new_array, "option": new_option,
       "tuple": new_tuple, "map": new_map}


def braced(body):
    """The body of a closure: a record there would be read as a block."""
    return f"{{ {body} }}" if body.startswith("{") and not body.startswith("{\n") else body


def condition(scope):
    chosen = random.random()
    arrays = any_place(scope, (STR, R0, V, R2), array)
    if arrays and chosen < .5:
        place, _ = random.choice(arrays)
        size = random.randint(0, 3)
        return f"{place.text}->Array.length > {size}", lambda env: len(place.get(env)) > size
    alike = [places(scope, t) for t in (STR, R0, V, array(STR), option(R0))]
    alike = [found for found in alike if len(found) > 1]
    if alike and chosen < .75:
        a, b = random.sample(random.choice(alike), 2)
        return f"{a.text} == {b.text}", lambda env: a.get(env) == b.get(env)
    number, number_run = expression(scope, INT, 0)
    limit = random.randint(0, 9)
    return f"{number} < {limit}", lambda env: number_run(env) < limit


def call(scope, function, depth):
    args = [expression(scope, t, depth - 1) for t in function.params]
    texts = [text for text, _ in args]
    name = body_run = None
    if function.callback is not None:
        name = fresh("c")
        inner = scope.block()
        inner.add(name, function.callback)
        body, body_run = block(inner, random.randint(1, 3), max(depth - 1, 0))
        texts.append(f"{name} => {{\n{body}\n}}")

    def run(env):
        values = [arg_run(env) for _, arg_run in args]
        return function.run(values, lambda value: body_run(env.inner(**{name: value})))
    return f"{function.name}({', '.join(texts)})", run


# Statements.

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
    changeable = any(scope.can_change(variable) for variable in scope.variables)
    if chosen < .13 or not changeable and chosen < .5:
        return let_value(scope, depth)
    if chosen < .36:
        return set_place(scope, depth)
    if chosen < .54:
        return change_array(scope, depth)
    if chosen < .58:
        return change_map(scope, depth)
    if scope.depth > 4:
        return None
    if chosen < .64:
        return if_statement(scope, depth)
    if chosen < .72:
        return each_element(scope, depth)
    if chosen < .76:
        return count_loop(scope, depth)
    if chosen < .79 and (scope.loop or scope.result):
        return leave(scope, depth)
    if chosen < .82:
        return let_closure(scope, depth)
    if chosen < .86:
        return change_shared(scope, depth)
    if chosen < .90:
        return isolate(scope, depth)
    if chosen < .93 and scope.isolated:
        test, holds = condition(scope)
        return f'if {test} {{ panic("p") }}', lambda env: throw(Panic) if holds(env) else None
    if chosen < .96:
        body, body_run = block(scope.block(), random.randint(1, 4), depth - 1)
        return f"Arena.scope(() => {{\n{body}\n}})", lambda env: body_run(env.inner())
    if scope.functions:
        text, run = call(scope, random.choice(scope.functions), depth)
        return f"let _ = {text}", run
    return None


def throw(why):
    raise why


def let_value(scope, depth):
    t = random.choice(TYPES)
    value, value_run = expression(scope, t, depth)
    name, mutable = fresh(), random.random() < .7
    scope.add(name, t, mutable)
    return (f"let {'mut ' if mutable else ''}{name}: {type_text(t)} = {value}",
            lambda env: env.declare(name, small(value_run(env))))


def set_place(scope, depth):
    t = random.choice(CHANGED)
    found = places(scope, t, mutable=True)
    if not found:
        return None
    place = random.choice(found)
    value, value_run = expression(scope, t, depth)
    return f"{place.text} = {value}", lambda env: place.set(env, small(value_run(env)))


def change_array(scope, depth):
    t = random.choice([STR, STR, R0, V, array(STR), R2])
    found = places(scope, array(t), mutable=True)
    if not found:
        return None
    place, chosen = random.choice(found), random.random()
    if chosen < .55:
        value, value_run = expression(scope.changing(place), t, depth)
        first = random.random() < .25

        def add(env):
            new = (value_run(env),)
            items = place.get(env)
            place.set(env, small(new + items if first else items + new))
        return f"{place.text}->Array.{'unshift' if first else 'push'}({value})", add
    if chosen < .7:
        name, mutable = fresh(), random.random() < .5
        scope.add(name, option(t), mutable)
        first = random.random() < .4

        def take(env):
            items = place.get(env)
            env.declare(name, items[:1] if first else items[-1:])
            place.set(env, items[1:] if first else items[:-1])
        return (f"let {'mut ' if mutable else ''}{name}: {type_text(option(t))} = "
                f"{place.text}->Array.{'shift' if first else 'pop'}", take)
    at, field = random.randint(0, 2), None
    to, held = f"{place.text}[{at}]", t
    if t == R0 and random.random() < .5:
        field = random.randrange(len(FIELDS[R0]))
        name, held = FIELDS[R0][field]
        to += f".{name}"
    value, value_run = expression(scope.changing(place), held, depth)

    def run(env):
        if len(place.get(env)) > at:
            new = value_run(env)
            items = place.get(env)
            if field is not None:
                new = replaced(items[at], field, new)
            place.set(env, replaced(items, at, small(new)))
    return f"if {place.text}->Array.length > {at} {{ {to} = {value} }}", run


def change_map(scope, depth):
    maps = any_place(scope, (R0, array(STR)), map_of, mutable=True)
    if not maps:
        return None
    place, held = random.choice(maps)
    key = random.choice("abc")
    if random.random() < .7:
        value, value_run = expression(scope.changing(place), held, depth)

        def add(env):
            new = value_run(env)
            place.set(env, tuple({**dict(place.get(env)), key: new}.items()))
        return f'{place.text}->Map.set("{key}", {value})', add

    def delete(env):
        place.set(env, tuple(entry for entry in place.get(env) if entry[0] != key))
    return f'let _ = {place.text}->Map.delete("{key}")', delete


def if_statement(scope, depth):
    test, holds = condition(scope)
    yes, yes_run = block(scope.inner(), random.randint(1, 3), depth - 1)
    no, no_run = block(scope.inner(), random.randint(1, 2), depth - 1)
    return (f"if {test} {{\n{yes}\n}} else {{\n{no}\n}}",
            lambda env: (yes_run if holds(env) else no_run)(env.inner()))


def loop(values, name, body_run):
    """Runs a body for each of `values(env)`, the variable `name` of it."""
    def run(env):
        for value in values(env):
            try:
                body_run(env.inner(**{name: value}))
            except Break:
                break
            except Continue:
                pass
    return run


def each_element(scope, depth):
    arrays = any_place(scope, (STR, R0, V, R2), array)
    if not arrays:
        return None
    place, element = random.choice(arrays)
    name, closure = fresh("e"), random.random() < .45
    inner = scope.block() if closure else scope.inner(loop=True)
    inner.add(name, element)
    body, body_run = block(inner, random.randint(1, 3), depth - 1)
    text = (f"{place.text}->Array.forEach({name} => {{\n{body}\n}})" if closure
            else f"for {name} in {place.text} {{\n{body}\n}}")
    return text, loop(place.get, name, body_run)


def count_loop(scope, depth):
    name, last = fresh("i"), random.randint(1, 3)
    inner = scope.inner(loop=True)
    inner.add(name, INT)
    body, body_run = block(inner, random.randint(1, 4), depth - 1)
    return (f"for {name} in 0 to {last} {{\n{body}\n}}",
            loop(lambda env: range(last + 1), name, body_run))


def leave(scope, depth):
    test, holds = condition(scope)
    if scope.loop and random.random() < .6:
        word, why = ("break", Break) if random.random() < .5 else ("continue", Continue)
        return f"if {test} {{ {word} }}", lambda env: throw(why) if holds(env) else None
    if scope.result is None:
        return None
    value, value_run = expression(scope, scope.result, depth - 1)
    return (f"if {test} {{ return {value} }}",
            lambda env: throw(Return(value_run(env))) if holds(env) else None)


def let_closure(scope, depth):
    t = random.choice([STR, R0, V, array(STR), R1])
    body, body_run = expression(scope.later(), t, depth)
    name = fresh("f")
    scope.closures.append((name, t))

    def run(env):
        kept = env.copy()
        env.declare(name, lambda: body_run(kept.inner()))
    return f"let {name} = (): {type_text(t)} => {braced(body)}", run


def change_shared(scope, depth):
    t = random.choice([R0, R1, V, array(STR), array(R0)])
    suited = [v.name for v in scope.variables if v.type == shared(t)]
    if not suited:
        value, value_run = expression(scope, t, depth)
        name = fresh("s")
        scope.add(name, shared(t))
        return (f"let {name}: {type_text(shared(t))} = Shared.make({value})",
                lambda env: env.declare(name, [value_run(env)]))
    name, param = random.choice(suited), fresh("p")
    # Inside `modify` another use of a `Shared` could wait for this one.
    inner = scope.block()
    inner.variables = [v for v in inner.variables if not is_shared(v.type)]
    inner.add(param, t, True)
    inner.closures = []
    inner.functions = [f for f in scope.functions if "Shared" not in f.text]
    body, body_run = block(inner, random.randint(1, 3), depth - 1)

    def run(env):
        held = env[name]
        env = env.inner(**{param: held[0]})
        body_run(env)
        held[0] = small(env[param])
    return f"{name}->Shared.modify((mut {param}) => {{\n{body}\n}})", run


def isolate(scope, depth):
    """What runs in `Task.isolate`; a panic there releases all it holds."""
    t = random.choice([STR, R0, V, array(STR)])
    inner = scope.later()
    inner.isolated, inner.result = True, t
    body, body_run = block(inner, random.randint(1, 4), depth - 1)
    last, last_run = expression(inner, t, depth - 1)
    name = fresh()
    scope.add(name, option(t), True)

    def run(env):
        kept = env.copy()
        try:
            body_run(kept)
            value = (last_run(kept),)
        except Panic:
            value = ()
        except Return as returned:
            value = (returned.value,)
        env.declare(name, value)
    return (f"let mut {name}: {type_text(option(t))} = switch Task.isolate(() => {{\n{body}\n{last}\n"
            "}) {\n| Ok(v) => Some(v)\n| Error(_) => None\n}", run)


# Whole functions.

def helper(i, functions, depth):
    """A function that others call, with a callback or not."""
    params = [random.choice(TYPES) for _ in range(random.randint(1, 3))]
    result, callback = random.choice(RESULTS), random.choice(CALLBACKS)
    param_names = [fresh("p") for _ in params]
    mutable = [random.random() < .5 for _ in params]
    variables = [Variable(*each) for each in zip(param_names, params, mutable)]
    scope = Scope(functions, variables, result)
    parts = []
    for _ in range(random.randint(1, 3)):
        parts.append(block(scope, random.randint(1, 2), depth))
        if callback is not None:
            value, value_run = expression(scope, callback, 1)
            parts.append((f"cb({value})", lambda env, run=value_run: env["cb"](run(env))))
    last, last_run = expression(scope, result, depth)

    def run(values, called):
        step()
        env = Env().inner(cb=called, **dict(zip(param_names, values)))
        try:
            for _, part_run in parts:
                part_run(env)
            return small(last_run(env))
        except Return as returned:
            return small(returned.value)
    signature = [f"{'mut ' if v.mutable else ''}{v.name}: {type_text(v.type)}" for v in variables]
    if callback is not None:
        signature.append(f"cb: {type_text(callback)} => unit")
    body = "\n".join(text for text, _ in parts)
    text = (f"let h{i} = ({', '.join(signature)}): {type_text(result)} => {{\n{body}\n{last}\n}}")
    return Function(f"h{i}", params, result, callback, run, text)


def test(i, functions, tasks):
    """A function that prints every variable it ends with, and what it prints."""
    global steps
    scope = Scope(functions)
    starts, printed = [], []
    for _ in range(4 if tasks else 3):
        t = random.choice(TASK_STARTS if tasks else STARTS)
        if tasks:
            name = fresh()
            value, value_run = expression(Scope(functions), t, 3)
        else:
            value, value_run = expression(scope, t, 2)
            name = fresh()
            scope.add(name, t, True)
        starts.append((name, t, value, value_run))
    if tasks:
        for name, t, _, _ in starts:
            scope.add(name, t, True)
    body, body_run = block(scope, random.randint(6, 14), 3)
    ends = [(v.name, f"{v.name}->Shared.get" if is_shared(v.type) else v.name, v.type)
            for v in scope.variables]
    if not tasks:
        ends += [(name, f"{name}()", ("closure", t)) for name, t in scope.closures]

    steps = 0
    env = Env()
    for name, _, _, value_run in starts:
        env.declare(name, value_run(env))
    if tasks:
        for name, *_ in starts:
            small(env[name])
    body_run(env)
    for name, _, t in ends:
        value = env[name]
        if t[0] == "closure":
            t, value = t[1], value()
        elif is_shared(t):
            t, value = t[1], value[0]
        printed.append(f"{name} {shown(t, value, top=True)}")
    if sum(map(len, printed)) > 20000:
        raise TooBig

    write = "out->Array.push" if tasks else "Console.log"
    prints = "\n".join(f"{write}(`{name} ${{{value}}}`)" for name, value, _ in ends)
    if not tasks:
        lets = "\n".join(f"let mut {name}: {type_text(t)} = {value}" for name, t, value, _ in starts)
        return f'let t{i} = () => {{\nConsole.log("# t{i}")\n{lets}\n{body}\n{prints}\n}}', printed
    params = ", ".join(f"mut {name}: {type_text(t)}" for name, t, _, _ in starts)
    args = ", ".join(name for name, *_ in starts)
    lets = "\n".join(f"let {name}: {type_text(t)} = {value}" for name, t, value, _ in starts)
    return f"""let u{i} = ({params}): string => {{
let mut out: array<string> = []
{body}
{prints}
out->Array.join("\\n")
}}
let t{i} = () => {{
Console.log("# t{i}")
{lets}
let all = Array.make(8, 0)->Task.map(_ => {{
let mut last = ""
for k in 1 to 20 {{
let s = u{i}({args})
if k > 1 && s != last {{ panic("changed under us") }}
last = s
}}
last
}})
for s in all {{ if s != all->Array.unsafeGet(0) {{ panic("tasks differ") }} }}
Console.log(all->Array.unsafeGet(0))
}}""", printed


def program(seed, size, tasks=False):
    """The source of a program with `size` tests, and what it prints."""
    global names
    random.seed(seed)
    sys.setrecursionlimit(20000)
    names = 0
    functions = []
    for i in range(6):
        functions.append(helper(i, list(functions), 2))
    tests, expected, i = [], [], 0
    while len(tests) < size:
        i += 1
        try:
            text, printed = test(i, functions, tasks)
        except (TooBig, RecursionError):
            continue
        tests.append((i, text))
        expected += [f"# t{i}"] + printed
    source = "\n".join([f.text for f in functions] + [text for _, text in tests])
    calls = "\n".join(f"t{i}()" for i, _ in tests)
    return (f"{DECLARATIONS}{source}\n"
            f"pub let main = (_args: array<string>): result<unit, Error.t> => {{\n{calls}\nOk()\n}}\n",
            "\n".join(expected) + "\n")


def tasks_program(seed, size):
    return program(seed, size, tasks=True)
