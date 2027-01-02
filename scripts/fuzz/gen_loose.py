"""Programs written without care for their types.

Each expression is made for the type it should have, but now and then for
another one, and nearly nothing is annotated. What the type checker refuses is
taken out, line by line or function by function, until it accepts the rest. So
what is left is not what a person would write, and nobody knows what it
prints; but the second look at the types and at the code has to agree with
the first, both builds have to do the same, and nothing may crash or leak.

The programs lean on what decides a type late or for more than one use: cells
(`Shared`) that outlive a function, `let`s that are generic or not, traits
with a parameter, `opaque` types in their own file and in another, derives
with attributes, and functions with a `where` of their own inside those.
"""
import random
import re

# A type is a name, or a tuple of a kind and the types in it. `("var", "a")`
# is the type variable `'a`.
SIMPLE = ["int", "string", "bool", "key", "name", "code", "half", "big", "nil"]
# `opaque` types of another file, that are stored as numbers or not at all.
STORED = ["code", "half", "big", "nil"]
SHOWN = {
    "option": "option<%s>",
    "array": "array<%s>",
    "tuple": "(%s, %s)",
    "fn": "((%s) => %s)",
    "map": "Map.t<%s, %s>",
    "cell": "Shared.t<%s>",
    "box": "box<%s>",
    "part": "part<%s>",
    "pick": "pick<%s>",
    "own": "own<%s>",
    "sum": "sum<%s>",
    "held": "Keys.held<%s>",
}

KEYS = """pub opaque type key = string
pub let key = (n: int): key => `k${n}`
pub let other = (_: int): key => "b"
pub let size = (k: key): int => k->String.length
impl Hash for key = { let hash = (_: key) => 3 }
impl Eq for key = { let equal = (a: key, b: key) => a->String.length == b->String.length }
impl Ord for key = { let compare = (a: key, b: key) => compare(a->String.length, b->String.length) }
pub opaque type code = int
pub opaque type half = f32
pub opaque type big = i128
pub opaque type nil = unit
pub let code = (n: int): code => n * 3
pub let half = (n: int): half => if n > 5 { 0.5f32 } else { 1.5f32 }
pub let big = (n: int): big => if n > 5 { 170141183460469231731687303715884105727i128 } else { 7i128 }
pub let nil = (_: int): nil => ()
impl From<string> for code = { let from = s => s->String.length }
impl From<string> for half = { let from = _ => 2.5f32 }
impl From<string> for big = { let from = _ => 9i128 }
impl From<string> for nil = { let from = _ => () }
impl From<string> for key = { let from = s => s }
pub opaque type held<'a> = option<'a>
pub let hold = (x: 'a): held<'a> => Some(x)
pub let give = (h: held<'a>): 'a => switch h { | Some(x) => x | None => panic("empty") }
"""

PRELUDE = """trait Conv<'k> = { let conv: self => 'k }
trait Zero = { let zero: () => self }
type box<'a> = {v: 'a}
type part<'a> = {w: 'a, mut n: int, o?: 'a}
type pick<'a> = One('a) | Two(int, 'a) | Named({at: 'a, more?: int}) | Neither
type sum<'a> = {s: 'a, f?: int => int}
opaque type own<'a> = array<'a>
opaque type name = string
impl Eq for sum<int> = { let equal = (x, y) => x.s == y.s }
impl Num for sum<int> = {
  let add = (x, y) => {s: x.s + y.s}
  let subtract = (x, y) => {s: x.s - y.s}
  let multiply = (x, y) => {s: x.s * y.s}
  let divide = (x, _) => x
  let remainder = (_, y) => y
  let negate = x => {s: -x.s}
}
impl Conv<int> for int = { let conv = n => n }
impl Conv<string> for string = { let conv = s => s }
impl Conv<string> for bool = { let conv = b => `${b}` }
impl Conv<'a> for box<'a> = { let conv = b => b.v }
impl Conv<'a> for sum<'a> = { let conv = b => b.s }
impl Conv<box<'a>> for option<'a> where 'a: Zero = { let conv = o => {v: o ?? Zero.zero()} }
impl Conv<array<'a>> for array<'a> = { let conv = xs => xs->Array.concat(xs) }
impl Conv<int> for Keys.key = { let conv = k => Keys.size(k) }
impl Conv<Keys.code> for Keys.half = { let conv = _ => Keys.code(4) }
impl Conv<Keys.nil> for Keys.code = { let conv = _ => Keys.nil(4) }
impl From<string> for name = { let from = s => s }
impl Zero for int = { let zero = () => 5 }
impl Zero for string = { let zero = () => "zz" }
impl Zero for bool = { let zero = () => true }
impl Zero for option<'a> where 'a: Zero = { let zero = () => Some(Zero.zero()) }
impl Zero for array<'a> where 'a: Zero = { let zero = () => [Zero.zero()] }
impl Zero for box<'a> where 'a: Zero = { let zero = () => {v: Zero.zero()} }
impl Zero for name = { let zero = () => "z" }
impl Zero for Keys.key = { let zero = () => Keys.key(0) }
impl Zero for Keys.code = { let zero = () => Keys.code(0) }
impl Zero for Keys.half = { let zero = () => Keys.half(0) }
impl Zero for Keys.big = { let zero = () => Keys.big(0) }
impl Zero for Keys.nil = { let zero = () => Keys.nil(0) }
impl Zero for ('a, 'b) where 'a: Zero, 'b: Zero = { let zero = () => (Zero.zero(), Zero.zero()) }
impl Zero for pick<'a> where 'a: Zero = { let zero = () => One(Zero.zero()) }
impl Zero for own<'a> = { let zero = () => [] }
impl Zero for Keys.held<'a> where 'a: Zero = { let zero = () => Keys.hold(Zero.zero()) }
impl Zero for (('a) => 'b) where 'b: Zero = { let zero = () => _ => Zero.zero() }
impl Show for name = { let show = (_: name) => "a name" }
let id = x => x
let first = ((a, _)) => a
let same = v => v == v
let mine = (xs: array<'a>): own<'a> => xs
let named = (s: string): name => s
let sure = (x: 'a): result<'a, string> => Ok(x)
let fail = (_: 'a): result<'a, string> => Error("wrong")"""

FIELD = ("var", "field")
FIELD_ASKS = ["'field: Show", "'field: Show, 'field: Eq", "'field: Show, 'field: Eq, 'field: Zero"]
# An attribute of the derive: its function, the type it gives, and a use of it
# on an `int`, a `string` and an `option<int>`.
HOOKS = [
    ("(n: 'field) => n", FIELD, ["1", '"s"', "Some(2)"]),
    ("(n: 'field) => Some(n)", ("option", FIELD), ["1", '"s"', "Some(2)"]),
    ("(g: 'field => string) => g", ("fn", FIELD, "string"), ['q => "h"', "q => `${q}`", "Zero.zero()"]),
    ("(n: 'field, ~k=2) => (n, k)", ("tuple", FIELD, "int"), ["1, ~k=3", '"s"', "None"]),
    ("(n: int) => n", "int", ["4", "late", "id(5)"]),
    ("late", "int", None),
]


class Program:
    """Pieces of text, most of them a line. Some can go alone; with others
    goes the whole item, a function or a declaration, that they belong to."""

    def __init__(self):
        self.lines = []
        self.items = 0

    def fixed(self, text):
        self.lines += [(line, None, False) for line in text.split("\n")]

    def item(self, lines):
        """`lines`, of which those that are a list hold lines to go alone."""
        self.items += 1
        for line in lines:
            alone = isinstance(line, list)
            self.lines += [(one, self.items, alone) for one in (line if alone else [line])]

    def text(self):
        return "\n".join(line for line, _, _ in self.lines) + "\n"

    def drop(self, numbers):
        """Takes out what is wrong at these lines; whether there was any."""
        gone, items, number = set(), set(), 1
        for i, (text, item, alone) in enumerate(self.lines):
            after = number + text.count("\n") + 1
            if any(number <= wrong < after for wrong in numbers):
                if alone:
                    gone.add(i)
                elif item is not None:
                    items.add(item)
            number = after
        kept = [line for i, line in enumerate(self.lines)
                if i not in gone and line[1] not in items]
        less = len(kept) < len(self.lines)
        self.lines = kept
        return less


class Maker:
    def __init__(self, rng):
        self.rng = rng
        # How often an expression is made for another type than it should have.
        self.wild = rng.choice([0, 0.01, 0.03, 0.06])
        self.count = 0
        self.variables = []     # the type variables in scope
        self.functions = [      # at the top: name, parameters, what they give
            ("id", [(None, ("var", "i"), False)], ("var", "i")),
            ("first", [(None, ("tuple", ("var", "i"), ("var", "j")), False)], ("var", "i")),
            ("same", [(None, ("var", "i"), False)], "bool"),
        ]
        self.cells = []         # at the top: name, type
        self.gives = None       # what the function around gives

    def fresh(self, prefix="x"):
        self.count += 1
        return f"{prefix}{self.count}"

    def one(self, *choices):
        return self.rng.choice(choices)

    def often(self, share):
        return self.rng.random() < share

    # Types.

    def type(self, depth=2):
        choices = ["int", "int", "string", "string", "bool", "key", "name", self.one(*STORED)]
        choices += self.variables * 3
        if depth > 0:
            choices += ["option", "option", "array", "tuple", "box", "fn", "cell", "map", "part",
                        "pick", "own", "held", "sum"]
        kind = self.rng.choice(choices)
        if isinstance(kind, tuple) or kind in SIMPLE:
            return kind
        if kind in ("tuple", "fn"):
            return kind, self.type(depth - 1), self.type(depth - 1)
        if kind == "map":
            return kind, self.one("int", "string", "key", "code", *self.variables), self.type(depth - 1)
        return kind, self.type(depth - 1)

    def shown(self, type_):
        if isinstance(type_, str):
            return f"Keys.{type_}" if type_ == "key" or type_ in STORED else type_
        if type_[0] == "var":
            return f"'{type_[1]}"
        return SHOWN[type_[0]] % tuple(self.shown(part) for part in type_[1:])

    def variables_of(self, type_, found):
        if isinstance(type_, tuple):
            if type_[0] == "var":
                if type_ not in found:
                    found.append(type_)
            else:
                for part in type_[1:]:
                    self.variables_of(part, found)
        return found

    def at(self, type_, map_):
        if isinstance(type_, str):
            return type_
        if type_[0] == "var":
            return map_.get(type_, type_)
        return (type_[0], *(self.at(part, map_) for part in type_[1:]))

    def fits(self, general, type_, map_):
        if isinstance(general, str):
            return general == type_
        if general[0] == "var":
            return map_.setdefault(general, type_) == type_
        return (isinstance(type_, tuple) and general[0] == type_[0]
                and all(self.fits(a, b, map_) for a, b in zip(general[1:], type_[1:])))

    # Expressions. `scope` is a list of names with their types.

    def expr(self, scope, type_, depth):
        if self.often(self.wild):
            type_ = self.type()
        known = [name for name, its in scope if its == type_]
        ways = ["known"] * ((4 if depth > 0 else 12) if known else 0)
        ways += ["literal"] * (1 if depth > 0 else 3)
        if depth > 0:
            ways += ["call", "call", "call", "branch", "switch", "switch", "work", "conv", "round",
                     "read", "local"]
            if self.often(0.2):
                ways += ["beside", "tried", "tried", "index"]
        for _ in range(6):
            made = getattr(self, f"{self.rng.choice(ways)}_")(scope, type_, depth)
            if made:
                return made
        return self.rng.choice(known) if known else self.literal_(scope, type_, 0)

    def known_(self, scope, type_, _depth):
        return self.rng.choice([name for name, its in scope if its == type_])

    def literal_(self, scope, type_, depth):
        depth = max(depth - 1, 0)
        some = lambda of: self.expr(scope, of, depth)
        if type_ == "int":
            return self.one("1", "2", str(self.rng.randint(3, 99999)))
        if type_ == "string":
            return self.one('"a"', '"bcd"')
        if type_ == "bool":
            if depth == 0:
                return self.one("true", "false")
            other = self.type(1)
            a, b = some(other), some(other)
            return self.one(f"({a} == {b})", f"({a} != {b})", f"(compare({a}, {b}) < 0)",
                            f"same({a})")
        if type_ == "key":
            return f"Keys.{self.one('key', 'key', 'other')}({some('int')})"
        if type_ == "name":
            return f"named({some('string')})"
        if type_ in STORED:
            return f"Keys.{type_}({some('int')})"
        kind = type_[0]
        if kind == "var":
            return "Zero.zero()"
        if kind == "tuple":
            return f"({some(type_[1])}, {some(type_[2])})"
        if kind == "fn":
            x = self.fresh()
            return f"({x} => {self.expr([*scope, (x, type_[1])], type_[2], depth)})"
        if kind == "map":
            return self.one("Map.make()",
                            f"Map.fromEntries([({some(type_[1])}, {some(type_[2])})])")
        held = type_[1]
        if kind == "option":
            return "None" if self.often(0.3) else f"Some({some(held)})"
        if kind == "array":
            return f"[{', '.join(some(held) for _ in range(self.rng.randint(0, 2)))}]"
        if kind in ("box", "sum"):
            return f"{{{'v' if kind == 'box' else 's'}: {some(held)}}}"
        if kind == "part":
            more = "" if self.often(0.5) else f", o: {some(held)}"
            return f"{{w: {some(held)}, n: {some('int')}{more}}}"
        if kind == "pick":
            return self.one("Neither", f"One({some(held)})", f"Two({some('int')}, {some(held)})",
                            f"Named({{at: {some(held)}}})",
                            f"Named({{at: {some(held)}, more: {some('int')}}})")
        if kind == "own":
            return f"mine([{some(held)}])"
        return f"{'Keys.hold' if kind == 'held' else 'Shared.make'}({some(held)})"

    def call_(self, scope, type_, depth):
        functions = self.functions[:]
        self.rng.shuffle(functions)
        for name, params, gives in functions:
            map_ = {}
            if self.fits(gives, type_, map_):
                return f"{name}({self.arguments(scope, params, map_, depth)})"
        return None

    def arguments(self, scope, params, map_, depth):
        out = []
        for label, type_, default in params:
            for var in self.variables_of(type_, []):
                map_.setdefault(var, self.type(1))
            if default and self.often(0.5):
                continue
            value = self.expr(scope, self.at(type_, map_), depth - 1)
            out.append(f"~{label}={value}" if label else value)
        return ", ".join(out)

    def local_(self, scope, type_, depth):
        """A call of a function that is a value here."""
        near = [(name, its) for name, its in scope
                if isinstance(its, tuple) and its[0] == "fn" and its[2] == type_]
        if near:
            name, its = self.rng.choice(near)
            return f"{name}({self.expr(scope, its[1], depth - 1)})"
        return None

    def read_(self, scope, type_, depth):
        cells = [name for name, its in scope + self.cells if its == ("cell", type_)]
        if not cells and self.cells and self.often(0.2):
            cells = [self.rng.choice(self.cells)[0]]
        if not cells:
            return None
        cell = self.rng.choice(cells)
        if self.often(0.25):
            return f"{cell}->Shared.update({self.expr(scope, ('fn', type_, type_), depth - 1)})"
        return f"Shared.get({cell})"

    def branch_(self, scope, type_, depth):
        some = lambda of: self.expr(scope, of, depth - 1)
        return f"(if ({some('bool')}) {{ {some(type_)} }} else {{ {some(type_)} }})"

    def switch_(self, scope, type_, depth):
        some = lambda of, *more: self.expr([*scope, *more], of, depth - 1)
        kind = self.one("option", "array", "tuple", "box", "sum", "part", "pick", "own", "fallback")
        a, b, x, y = self.type(1), self.type(1), self.fresh(), self.fresh()
        if kind == "fallback":
            return f"({some(('option', type_))} ?? {some(type_)})"
        if kind == "option":
            cases = [f"Some({x}) => {some(type_, (x, a))}", f"None => {some(type_)}"]
        elif kind in ("array", "own"):
            cases = [f"[{x}, ...{y}] => {some(type_, (x, a), (y, ('array', a)))}",
                     f"_ => {some(type_)}"]
        elif kind == "tuple":
            cases = [f"({x}, {y}) => {some(type_, (x, a), (y, b))}"]
        elif kind == "box":
            cases = [f"{{v: {x}}} => {some(type_, (x, a))}"]
        elif kind == "sum":
            cases = [f"{{s: {x}}} => {some(type_, (x, a))}"]
        elif kind == "part":
            cases = [f"{{w: {x}, o: Some({y})}} => {some(type_, (x, a), (y, a))}",
                     f"{{o: {x}}} => {some(type_, (x, ('option', a)))}"]
        else:
            either = [f"One({x}) | Two(_, {x}) => {some(type_, (x, a))}",
                      f"Named({{at: {x}, more: {y}}}) => "
                      f"{some(type_, (x, a), (y, ('option', 'int')))}",
                      f"Two({y}, {x}) if {y} > 1 => {some(type_, (x, a), (y, 'int'))}"]
            cases = [*self.rng.sample(either, self.rng.randint(1, 3)), f"_ => {some(type_)}"]
        of = ("tuple", a, b) if kind == "tuple" else (kind, a)
        return f"(switch ({some(of)}) {{ | {' | '.join(cases)} }})"

    def work_(self, scope, type_, depth):
        """Something of the library, or a field."""
        some = lambda of: self.expr(scope, of, depth - 1)
        a, key = self.type(1), self.one("int", "string", "key")
        if type_ == "int":
            return self.one(f"({some('int')} + {some('int')})", f"{some(('part', a))}.n",
                            f"Keys.size({some('key')})", f"Array.length({some(('own', a))})")
        if type_ == "string":
            return f"`${{{some(self.type())}}}`"
        if not isinstance(type_, tuple):
            return None
        if type_[0] in ("array", "own"):
            made = f"{some(('array', a))}->Array.map({some(('fn', a, type_[1]))})"
            return made if type_[0] == "array" else f"mine({made})"
        if type_[0] == "option":
            held = type_[1]
            return self.one(f"{some(('option', a))}->Option.map({some(('fn', a, held))})",
                            f"{some(('array', held))}->Array.at(0)",
                            f"{some(('map', key, held))}->Map.get({some(key)})",
                            f"{some(('part', held))}.o")
        return None

    def conv_(self, scope, type_, depth):
        ways = {"int": ["int", "key"], "string": ["string", "bool"]}.get(type_, [])
        if type_[0] in ("array", "box"):
            ways = [type_ if type_[0] == "array" else ("option", type_[1])]
        from_ = self.one(("box", type_), *ways)
        if self.often(0.2):
            from_ = self.one(*self.variables, self.type(1))
        return f"Conv.conv({self.expr(scope, from_, depth - 1)})"

    def round_(self, scope, type_, depth):
        """The value put into something and taken out of it."""
        some = lambda of: self.expr(scope, of, depth - 1)
        return self.one(f"id({some(type_)})", f"first(({some(type_)}, {some(self.type(1))}))",
                        f"{some(('box', type_))}.v", f"Keys.give({some(('held', type_))})",
                        "Zero.zero()")

    def beside_(self, scope, type_, depth):
        other = self.expr(scope, self.type(1), depth - 1)
        return f"first(Task.both(() => {self.expr(scope, type_, depth - 1)}, () => {other}))"

    def index_(self, scope, type_, depth):
        some = lambda of: self.expr(scope, of, depth - 1)
        return f"({some(('array', type_))}->Array.at(-1) ?? {some(type_)})"

    def tried_(self, scope, type_, depth):
        """The value through a function that a `try` may leave, with an error
        that becomes one of another type."""
        x, y, e, a = self.fresh(), self.fresh(), self.fresh(), self.type(1)
        some = lambda of, *more: self.expr([*scope, *more], of, depth - 1)
        error = self.one("string", "key", "name", *STORED)
        return (f"(switch ((): result<{self.shown(type_)}, {self.shown(error)}> => {{ "
                f"let {x} = try {self.one('sure', 'fail')}({some(a)})\n"
                f"Ok({some(type_, (x, a))}) }})() {{ | Ok({y}) => {y} "
                f"| Error({e}) => {some(type_, (e, error))} }})")

    # Statements: each is a text and the names it gives.

    def statements(self, scope, depth, count, indent="  "):
        out, scope = [], list(scope)
        kinds = ["let", "let", "function", "function", "asks", "update", "update", "update",
                 "old", "use", "use", "pair", "rec", "mut", "drop", "leave", "loop", "cell", "alike",
                 "alike", "adds"]
        for _ in range(count):
            made = getattr(self, f"{self.rng.choice(kinds)}_statement")(scope, depth)
            if made:
                out.append([indent + line for line in made])
        return out, scope

    def cells_near(self, scope):
        return [(name, its) for name, its in scope + self.cells
                if isinstance(its, tuple) and its[0] == "cell"]

    def let_statement(self, scope, depth):
        x, type_ = self.fresh(), self.type()
        note = f": {self.shown(type_)}" if self.often(0.15) else ""
        made = [f"let {x}{note} = {self.expr(scope, type_, depth)}"]
        scope.append((x, type_))
        return made

    def old_statement(self, scope, _depth):
        near = self.cells_near(scope)
        if not near:
            return None
        x, (cell, type_) = self.fresh(), self.rng.choice(near)
        scope.append((x, type_[1]))
        if self.often(0.5):
            self.gives = type_[1]
        return [f"let {x} = Shared.get({cell})"]

    def cell_statement(self, scope, depth):
        x, type_ = self.fresh("c"), self.type(1)
        first, holds = self.one(("None", ("option", type_)), ("[]", ("array", type_)),
                                (self.expr(scope, type_, depth), type_))
        scope.append((x, ("cell", holds)))
        return [f"let {x} = Shared.make({first})"]

    def function_statement(self, scope, depth):
        f, x = self.fresh("f"), self.fresh()
        takes, gives, outer = self.type(1), self.type(1), self.variables
        if self.often(0.4):
            own = ("var", f"l{self.count}")
            self.variables = [*outer, own]
            takes = self.one(own, own, ("option", own))
        note = f": {self.shown(takes)}" if self.often(0.3) else ""
        made = [f"let {f} = ({x}{note}) => {self.expr([*scope, (x, takes)], gives, depth)}"]
        if set(self.variables_of(takes, [])) - set(outer):
            self.variables = outer
            takes = self.type(0)
        self.variables = outer
        scope.append((f, ("fn", takes, gives)))
        return made

    def asks_statement(self, scope, depth):
        """A function that says what it asks of a type, its own or one of the
        code around it."""
        f, x = self.fresh("f"), self.fresh()
        own = self.one(("var", f"w{self.count}"), *self.variables)
        trait, body, gives = self.one(
            ("Show", f"`${{{x}}}`", "string"), ("Num", f"{x} + {x}", own),
            ("Eq", f"{x} == {x}", "bool"), ("Zero", f"[{x}, Zero.zero()]", ("array", own)),
            ("Hash", f"Map.fromEntries([({x}, 1)])", ("map", own, "int")))
        asks = f"{self.shown(own)}: {trait}"
        if trait == "Hash":
            asks += f", {self.shown(own)}: Eq"
        if own not in self.variables:
            own_here = self.type(0)
            gives = self.at(gives, {own: own_here})
        else:
            own_here = own
        scope.append((f, ("fn", own_here, gives)))
        name = self.shown(own)
        more = f", _: {self.shown(self.type(0))}" if self.often(0.1) else ""
        return [f"let {f} = ({x}: {name}{more}) where {asks} => {body}"]

    def update_statement(self, scope, depth):
        near = self.cells_near(scope)
        if not near:
            return None
        cell, type_ = self.rng.choice(near)
        value = self.expr(scope, type_[1], depth)
        if self.variables and self.often(0.4):
            part = self.expr(scope, self.rng.choice(self.variables), 1)
            ways = {"option": [f"Some(Conv.conv({part}))", f"Some({part})"],
                    "array": [f"[Conv.conv({part})]", f"[{part}]"],
                    "fn": [f"(z => {part})", "(z => Conv.conv(z))"]}
            kind = type_[1][0] if isinstance(type_[1], tuple) and self.often(0.9) else None
            value = self.one(*ways.get(kind, sum(ways.values(), [])))
        return [f"let _ = {cell}->Shared.update(_ => {value})"]

    def pair_statement(self, scope, depth):
        x, y, a, b = self.fresh(), self.fresh(), self.type(), self.type(1)
        made = [f"let ({x}, {y}) = {self.expr(scope, ('tuple', a, b), depth)}"]
        scope += [(x, a), (y, b)]
        return made

    def leave_statement(self, scope, depth):
        if self.gives is None:
            return None
        x, type_ = self.fresh(), self.type(1)
        made = [f"let Some({x}) = {self.expr(scope, ('option', type_), depth)} "
                f"else {{ return {self.expr(scope, self.gives, 1)} }}"]
        scope.append((x, type_))
        return made

    def rec_statement(self, scope, depth):
        f, n, x, y = self.fresh("r"), self.fresh("n"), self.fresh(), self.fresh()
        takes, gives = self.type(1), self.type()
        inner = [*scope, (x, takes)]
        made = [f"let rec {f} = ({n}, {x}) => if {n} == 0 {{ {self.expr(inner, gives, depth - 1)} }} "
                f"else {{ {f}({n} - 1, {self.expr(inner, takes, depth - 1)}) }}",
                f"let {y} = {f}(2, {self.expr(scope, takes, depth - 1)})"]
        scope.append((y, gives))
        return made

    def mut_statement(self, scope, depth):
        x, type_ = self.fresh("m"), self.type(1)
        made = [f"let mut {x} = {self.expr(scope, ('array', type_), depth)}",
                f"{x}->Array.push({self.expr(scope, type_, depth)})"]
        scope.append((x, ("array", type_)))
        return made

    def drop_statement(self, scope, depth):
        return [f"let _ = {self.expr(scope, self.type(), depth)}"]

    def alike_statement(self, scope, depth):
        """Makes two types one, which may give what was asked of either."""
        if not scope:
            return None
        (x, type_), (y, of) = self.rng.choice(scope), self.rng.choice(scope)
        other = self.expr(scope, type_, depth - 1)
        if self.often(0.4):
            other = self.one(y, f"{{s: {y}}}", f"{{v: {y}}}", f"Conv.conv({y})", f"Some({y})")
        return [f"let _ = [{x}, {other}]"]

    def adds_statement(self, scope, _depth):
        if not scope:
            return None
        x = self.rng.choice(scope)[0]
        return [f"let _ = {x} {self.one('+', '==')} {x}"]

    def use_statement(self, scope, depth):
        type_ = self.rng.choice(self.variables) if self.variables else self.type()
        return [f"let _ = same({self.expr(scope, type_, depth - 1)})"]

    def loop_statement(self, scope, _depth):
        near = self.cells_near(scope)
        if not near:
            return None
        x, type_, (cell, held) = self.fresh(), self.type(1), self.rng.choice(near)
        value = self.expr([*scope, (x, type_)], held[1], 1)
        return [f"for {x} in {self.expr(scope, ('array', type_), 1)} "
                f"{{ let _ = {cell}->Shared.update(_ => {value}) }}"]

    # Items.

    def derive(self, program):
        """A derive with an attribute, a type that asks for it, and what
        calls it."""
        rng = self.rng
        self.variables, self.gives = [FIELD], None
        body, holds, uses = self.one(*HOOKS)
        scope = [("f.value", FIELD), ("f.name", "string"), ("f.index", "int")]
        if self.often(0.9):
            # What is given alone, without a call, is what the attribute is.
            scope.append(("f.attrs.hook", ("option", holds)))
        else:
            uses = None
        helper = []
        if self.often(0.5):
            # No field is at hand there, so it names no `'field`.
            self.variables = []
            made, near = self.statements([], 2, 1, "    ")
            if self.often(0.5):
                made, near = [], []
                made.append([f"    {self.asks_statement(near, 2)[0]}"])
            helper = [line for lines in made for line in lines]
            scope += near
            self.variables = [FIELD]
        inside, scope = self.statements(scope, 1, rng.randint(2, 5), "      ")
        last = self.one(*(name for name, _ in scope if not name.startswith("f.attrs")))
        each = ["    Fields.map(v, f => {", *inside, f"      `${{{last}}}`",
                "    })->Array.join(\",\")"]
        if self.often(0.3):
            acc = self.fresh("acc")
            grown = self.expr([*scope, (acc, ("array", "string"))], ("array", "string"), 1)
            start = self.fresh("s")
            each = [f"    let {start} = [\"start\"]",
                    f"    let all = Fields.fold(v, {start}, (mut {acc}, f) => {{", *inside,
                    f"      {acc}->Array.push(`${{{last}}}`)", f"      let _ = {grown}",
                    f"      {acc}", "    })", f"    `${{{start}}} ${{all}}`"]
        program.item(["trait All = { let all: self => string }",
                      f"derive All for {'record'} "
                      f"where {self.one(*FIELD_ASKS)} = {{",
                      f"  @attribute(Field) let hook = {body}", "  let all = v => {", *helper,
                      *each, "  }", "}"])

        def used(at):
            if uses is None:
                return "" if holds != "int" or body != "late" or self.often(0.5) else "@hook "
            return "" if self.often(0.4) else f"@hook({uses[at]}) "

        program.item([f"@deriving(All) type rr<'a> = {{{used(0)}a: int, {used(1)}b: string, "
                      f"{used(2)}c: option<int>, z: 'a}}"])
        self.variables = []
        return [f"All.all({{a: {self.expr([], 'int', 1)}, b: {self.expr([], 'string', 1)}, "
                f"c: {self.expr([], ('option', 'int'), 1)}, z: {self.expr([], self.type(1), 1)}}})"
                for _ in range(2)]

    def impl(self, program):
        """An `impl` for a generic type, and what calls it."""
        held = ("var", "a")
        self.variables = [held]
        gives = self.type(1)
        of, value, scope = self.one(
            ("box<'a>", lambda x: f"{{v: {x}}}", [("b.v", held), ("b", ("box", held))]),
            ("pick<'a>", lambda x: f"One({x})", [("b", ("pick", held))]),
            ("own<'a>", lambda x: f"mine([{x}])", [("b", ("own", held)), ("b", ("array", held))]))
        self.gives = gives
        asks = self.one("", "", " where 'a: Show", " where 'a: Zero")
        inside, _ = self.statements(scope, 1, self.rng.randint(1, 3), "    ")
        program.item(["trait Op<'r> = { let op: self => 'r }",
                      f"impl Op<{self.shown(gives)}> for {of}{asks} = {{", "  let op = b => {", *inside,
                      f"    {self.expr(scope, gives, 1)}", "  }", "}"])
        self.variables, self.gives = [], None
        return [f"Op.op({value(self.expr([], self.type(1), 1))})" for _ in range(3)]

    def function(self, program, name):
        self.variables = [("var", f"a{name}"), ("var", f"b{name}")][:self.one(0, 1, 1, 1, 2)]
        params, heads, scope = [], [], []
        for i in range(self.rng.randint(1, 3)):
            type_ = self.type(1)
            if self.variables and self.often(0.4):
                type_ = self.rng.choice(self.variables)
            x = self.fresh("p")
            note = f": {self.shown(type_)}" if self.often(0.2) else ""
            if i > 0 and self.often(0.3):
                heads.append(f"~{x}{note}={self.expr(scope, type_, 1)}")
                params.append((x, type_, True))
            elif i > 0 and self.often(0.2):
                heads.append(f"~{x}{note}")
                params.append((x, type_, False))
            else:
                heads.append(f"{x}{note}")
                params.append((None, type_, False))
            scope.append((x, type_))
        self.gives = self.type()
        inside, scope = self.statements(scope, self.one(1, 1, 2), self.rng.randint(1, 4))
        gives = self.gives
        program.item([f"let {name} = ({', '.join(heads)}) => {{", *inside,
                      f"  {self.expr(scope, gives, 1)}", "}"])
        self.functions.append((name, params, gives))
        self.variables, self.gives = [], None

    def knot(self, program, name):
        """A function in which each line says something about the types of the
        same few names, in no order. Gives calls of it."""
        names = [self.fresh("p") for _ in range(self.one(1, 1, 2, 3))]
        head, lines = f"let {name} = ({', '.join(names)}) => {{", []
        for _ in range(self.rng.randint(3, 7)):
            a, b = self.one(*names), self.one(*names)
            kind = self.one("conv", "conv", "asks", "asks", "alike", "alike", "both")
            if kind == "alike":
                if self.often(0.5):
                    b = f"{{s: {b}}}"
                else:
                    b = self.one(b, f"{{v: {b}}}", f"Some({b})", f"[{b}]", f"({b}, {a})",
                                 f"Conv.conv({b})", f"{{w: {b}, n: 1}}")
                lines.append([f"  let _ = [{a}, {b}]"])
            elif kind == "asks":
                lines.append([f"  let _ = {self.one(f'{a} + {a}', f'{a} + {a}', f'{a} == {a}', f'`${{{a}}}`')}"])
            else:
                x = self.fresh("k")
                made = f"Conv.conv({a})" if kind == "conv" else f"[Conv.conv({a}), Conv.conv({b})]"
                lines.append([f"  let {x} = {made}"])
                names.append(x)
        program.item([head, *lines, f"  ({', '.join(self.rng.sample(names, 2))})"
                      if len(names) > 1 else f"  {names[0]}", "}"])
        given = ["3", "4", '"a"', "{s: 5}", "{s: 6}", "{v: 7}", "Keys.key(1)", "[1]", "Some(1)"]
        count = head.count(",") + 1
        return [f"{name}({', '.join(self.one(*given) for _ in range(count))})" for _ in range(2)]

    def program(self):
        rng, out = self.rng, Program()
        out.fixed(PRELUDE)
        for i in range(rng.randint(1, 3)):
            holds = self.one(("option", self.type(1)), ("array", self.type(1)),
                             ("fn", self.type(0), self.type(0)), ("map", "int", self.type(0)),
                             ("tuple", ("option", self.type(0)), ("array", self.type(0))))
            first = {"option": "None", "array": "[]", "fn": "x => x", "map": "Map.make()",
                     "tuple": "(None, [])"}[holds[0]]
            out.item([f"let g{i} = Shared.make({first})"])
            self.cells.append((f"g{i}", ("cell", holds)))
        # Its type is found only where it is used first.
        out.item(["let late = Zero.zero()"])
        if self.often(0.7):
            out.item(["let later = () => late + 1"])
        calls = []
        if self.often(0.5):
            calls += self.derive(out)
        if self.often(0.5):
            calls += self.impl(out)
        # They are small, and few of them say what is new.
        for i in range(rng.choice([0, 3, 12])):
            calls += self.knot(out, f"k{i}n")
        for i in range(rng.randint(0, 2) if calls else rng.randint(1, 3)):
            self.function(out, f"f{i}n")
            if self.often(0.25):
                out.item([f"let v{i} = {self.expr([], self.type(), 2)}"])
        own = self.functions[3:]
        lines, scope = [], []
        for name, params, _ in own * 2:
            lines.append([f"  Console.log({name}({self.arguments(scope, params, {}, 1)}))"])
        for _ in range(rng.randint(1, 5)):
            if self.often(0.25):
                made, scope = self.statements(scope, 2, 1)
                lines += made
            else:
                lines.append([f"  Console.log({self.expr(scope, self.type(), 2)})"])
        lines += [[f"  Console.log({call})"] for call in calls]
        lines += [[f"  Console.log(Shared.get({name}))"] for name, _ in self.cells]
        lines += [["  Console.log(late + 1)"]]
        out.fixed("pub let main = (_: array<string>): result<unit, Error.t> => {")
        out.item(lines)
        out.fixed("  Ok()\n}")
        return out


# What the compiler says when it is wrong, and not the program.
OWN_FAULT = ["internal error", "cannot be compiled yet", "panicked", "stack overflow"]


def check(seed, trial):
    name = "program"
    (trial.folder / "Keys.hex").write_text(KEYS)
    program = Maker(random.Random(seed)).program()
    for _ in range(40):
        code, said = trial.build(program.text(), name)
        if code == 0:
            return trial.both_ways(name)
        if code != 1 or any(fault in said for fault in OWN_FAULT):
            return [f"hex build: {trial.build_problem(code, said)}"]
        at = {int(line) for line in re.findall(rf"--> (?:\./)?{name}\.hex:(\d+):", said)}
        if not program.drop(at):
            return [f"refused where nothing can be taken out:\n{said.strip()[:2000]}"]
    return []
