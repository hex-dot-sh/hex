"""Random traits, impls and generic functions, for scripts/fuzz/fuzz.py.

`Kit` declares traits, with `impl`s for the built-in types, `Shapes` has types
of its own with theirs, and generic functions in all three files use them:
operations that are found by what they return, an `impl` with a `where`, one
for a single instance of a type or for a type inside another, a trait with a
type argument, functions with their types written and with all types inferred,
local functions, operations given as values. Which `impl` each call takes is
worked out here a second time, with types and values of Python's own.

A type is a tuple of its name and its arguments, `("var", "a")` for `'a`. A
value is an int, a str or a bool; the tag of a constructor and its fields; or
the elements of an array or a tuple: all in the order that Hex has them in.
"""
import random

BASE = [("int",), ("string",), ("bool",), ("money",)]
ARGS = {"option": 1, "array": 1, "tuple": 2, "result": 2, "box": 1, "either": 2, "tree": 1}
IN_KIT = {"int", "string", "bool", "option", "array", "tuple", "result", "var"}
OPERATIONS = {
    "text": "self => string",
    "size": "self => int",
    "mix": "(self, self) => self",
    "turn": "(self, int) => self",
    "make": "int => self",
    "zero": "() => self",
    "parts": "self => array<self>",
}
HELPERS = """
pub let clip = (s: string): string => String.slice(s, 0, 24) ?? s
pub let same = (_: 'z, x: 'z): 'z => x
pub let noneOf = (_: 'z): option<'z> => None
pub let emptyOf = (_: 'z): array<'z> => []
pub let okOf = (x: 'x, _: 'e): result<'x, 'e> => Ok(x)
pub let errorOf = (_: 'x, e: 'e): result<'x, 'e> => Error(e)
"""
SHAPES = """open Kit
pub type box<'a> = {item: 'a, tag: int}
pub type either<'a, 'b> = One('a) | Two('b) | Both('a, 'b)
pub type rec tree<'a> = Leaf | Node(tree<'a>, 'a, tree<'a>)
pub opaque type money = int
pub let money = (n: int): money => n
impl Show for money = { let show = m => { let n: int = m
`$${n}` } }
pub let boxOf = (x: 'x, n: int): box<'x> => {item: x, tag: n}
pub let oneOf = (x: 'x, _: 'y): either<'x, 'y> => One(x)
pub let twoOf = (_: 'x, y: 'y): either<'x, 'y> => Two(y)
pub let bothOf = (x: 'x, y: 'y): either<'x, 'y> => Both(x, y)
pub let leafOf = (_: 'z): tree<'z> => Leaf
pub let nodeOf = (x: 'z): tree<'z> => Node(Leaf, x, Leaf)
"""
A, B = ("var", "a"), ("var", "b")


def written(t):
    name, *args = t
    if name == "var":
        return f"'{args[0]}"
    if name == "tuple":
        return f"({', '.join(map(written, args))})"
    return name + (f"<{', '.join(map(written, args))}>" if args else "")


def names(t):
    """The names of the types that `t` is made of."""
    return {t[0]} | (set() if t[0] == "var" else set().union(*map(names, t[1:])))


def variables(t):
    if t[0] == "var":
        return {t}
    return set().union(*map(variables, t[1:]))


def put(t, types):
    """`t` with its variables replaced."""
    if t[0] == "var":
        return types.get(t, t)
    return (t[0], *(put(arg, types) for arg in t[1:]))


def match(pattern, t, types):
    """Whether `t` is an instance of `pattern`, filling in `types`."""
    if pattern[0] == "var":
        return types.setdefault(pattern, t) == t
    return pattern[0] == t[0] and len(pattern) == len(t) and all(
        match(p, a, types) for p, a in zip(pattern[1:], t[1:]))


def shown(t, x):
    """As `${}` shows a value."""
    return x if t == ("string",) else inside(t, x)


def inside(t, x):
    name, *args = t
    if name == "string":
        # A text shown before, with its quotes, may be in it.
        escaped = x.replace("\\", "\\\\").replace('"', '\\"')
        return f'"{escaped}"'
    if name == "bool":
        return str(x).lower()
    if name == "money":
        return f"${x}"
    if name == "array":
        return f"[{', '.join(inside(args[0], y) for y in x)}]"
    if name == "tuple":
        return f"({', '.join(map(inside, args, x))})"
    if name == "box":
        return f"{{item: {inside(args[0], x[0])}, tag: {x[1]}}}"
    if name == "option":
        return f"Some({inside(args[0], x[1])})" if x[0] else "None"
    if name == "result":
        return f"{['Ok', 'Error'][x[0]]}({inside(args[x[0]], x[1])})"
    if name == "either":
        fields = [args[:1], args[1:], args][x[0]]
        return f"{['One', 'Two', 'Both'][x[0]]}({', '.join(map(inside, fields, x[1:]))})"
    if name == "tree":
        return "Leaf" if x[0] == 0 else (
            f"Node({inside(t, x[1])}, {inside(args[0], x[2])}, {inside(t, x[3])})")
    return str(x)


def clip(s):
    return s[:24]


class Impl:
    """An `impl` of the trait `trait` for the types that `pattern` stands for,
    whose variables need the traits `needs`; `does[operation](types, *args)`."""

    def __init__(self, trait, pattern, needs):
        self.trait, self.pattern, self.needs = trait, pattern, needs
        self.lines, self.does = [], {}

    def text(self):
        needs = ", ".join(f"{written(v)}: {t}" for v, t in self.needs)
        return (f"impl {self.trait} for {written(self.pattern)}"
                + (f" where {needs}" if needs else "") + " = {\n  " + "\n  ".join(self.lines) + "\n}\n")


class Function:
    """A generic function: `bounds` are pairs of a variable and what it needs."""

    def __init__(self, name, home):
        self.name, self.home = name, home
        self.vars, self.params, self.bounds = [A], [], set()


class Program:
    def __init__(self, seed):
        random.seed(seed)
        self.fresh = 0
        self.functions = []
        self.traits = {}
        for name in ("Aa", "Bb", "Cc"):
            kept = random.sample(list(OPERATIONS), random.randint(3, 6))
            if not {"text", "size"} & set(kept):
                kept.append("text")
            self.traits[name] = kept
        self.impls = []
        for trait in self.traits:
            for t in BASE:
                self.impls.append(self.base_impl(trait, t))
            for head in ARGS:
                self.impls += self.head_impls(trait, head)
        # `Into<'k>`: what each type is taken to is one other type.
        self.into = [
            (("int",), ("string",), "x => `${x}`", str),
            (("string",), ("int",), "x => String.length(x)", len),
            (("option", A), ("array", A), "x => switch x { | Some(y) => [y] | None => [] }",
             lambda x: x[1:]),
            (("array", A), ("option", A), "x => x[0]", lambda x: (1, x[0]) if x else (0,)),
            (("tuple", A, B), ("tuple", B, A), "((x, y)) => (y, x)", lambda x: (x[1], x[0])),
        ]
        self.into = random.sample(self.into, random.randint(2, 5))

    # The impls.

    def base_impl(self, trait, t):
        impl = Impl(trait, t, [])
        k, tag = random.randrange(2, 9), random.choice("pqrs")
        show = {"money": "money", "string": "string", "bool": "bool", "int": "int"}[t[0]]
        number = {"int": ("x", lambda x: x), "money": ("x", lambda x: x),
                  "string": ("String.length(x)", len),
                  "bool": ("(if x { 1 } else { 0 })", int)}[show]
        back = {"int": ("n", lambda n: n), "money": ("n", lambda n: n),
                "string": (f"`{tag}${{n}}`", lambda n: f"{tag}{n}"),
                "bool": ("n % 2 == 0", lambda n: n % 2 == 0)}[show]
        of, of_does = number
        to, to_does = back
        a, b = of.replace("x", "a"), of.replace("x", "b")
        wrap = lambda n: n % 1000
        self.fill(impl, {
            "text": (f"x => `{tag}{k}${{{of}}}`", lambda _, x: f"{tag}{k}{of_does(x)}"),
            "size": (f"x => ({of} + {k}) % 1000", lambda _, x: wrap(of_does(x) + k)),
            "mix": (f"(a, b) => {{ let n = ({a} * {k} + {b}) % 1000\n{to} }}",
                    lambda _, x, y: to_does(wrap(of_does(x) * k + of_does(y)))),
            "turn": (f"(x, m) => {{ let n = ({of} + m * {k}) % 1000\n{to} }}",
                     lambda _, x, m: to_does(wrap(of_does(x) + m * k))),
            "make": (f"m => {{ let n = (m + {k}) % 1000\n{to} }}",
                     lambda _, m: to_does(wrap(m + k))),
            "zero": (f"() => {{ let n = {k}\n{to} }}", lambda _: to_does(k)),
            "parts": ("x => [x, x]", lambda _, x: (x, x)),
        })
        return impl

    def fill(self, impl, ways):
        for name in self.traits[impl.trait]:
            text, does = ways[name]
            impl.lines.append(f"let {name} = {text}")
            impl.does[name] = does

    def head_impls(self, trait, head):
        """Those for the types of one name: one for all of them, or a few that
        no type is an instance of two of."""
        whole = (head, A, B)[:ARGS[head] + 1]
        pick = random.random()
        if pick < .6:
            return [self.whole_impl(trait, whole)]
        if pick < .7:
            return []
        if pick < .8 and ARGS[head] == 2:
            # Only where both are the same.
            return [self.whole_impl(trait, (head, A, A))]
        inner = [("int",), ("string",), ("array", A), ("option", ("int",)), ("tuple", A, ("bool",))]
        found = []
        for first in random.sample(inner, random.randint(1, 2)):
            pattern = (head, first, random.choice([("int",), B]))[:ARGS[head] + 1]
            found.append(self.fixed_impl(trait, pattern))
        return found

    def whole_impl(self, trait, pattern):
        """One that does its work with the operations of what is inside."""
        head, args = pattern[0], pattern[1:]
        needs = [(v, trait) for v in dict.fromkeys(args)]
        k, tag = random.randrange(1, 9), random.choice("wxyz")
        impl = Impl(trait, pattern, needs)
        # And one operation of another trait.
        other = random.choice([t for t in self.traits if t != trait])
        also = random.random() < .4 and "size" in self.traits[other]
        if also:
            impl.needs = needs + [(args[0], other)]

        def call(op, i, *given, of=trait):
            return lambda types, *xs: self.do(of, op, put(args[i], types), *[g(*xs) for g in given])

        def c(op, i=0, of=trait):
            """An operation of the `i`th thing inside."""
            return lambda types, *xs: self.do(of, op, put(args[i], types), *xs)
        T = trait
        more = lambda x: f"${{{other}.size({x})}}" if also else ""
        more_does = lambda types, x: str(c("size", of=other)(types, x)) if also else ""
        wrap = lambda n: n % 1000
        make2 = c("make", 1) if len(args) == 2 else None
        ways = {}
        if head == "option":
            ways = {
                "text": (f"o => switch o {{ | Some(x) => clip(`{tag}${{{T}.text(x)}}{more('x')}`) | None => \"{tag}\" }}",
                         lambda ts, o: clip(tag + c("text")(ts, o[1]) + more_does(ts, o[1])) if o[0] else tag),
                "size": (f"o => switch o {{ | Some(x) => ({T}.size(x) + {k}) % 1000 | None => {k} }}",
                         lambda ts, o: wrap(c("size")(ts, o[1]) + k) if o[0] else k),
                "mix": (f"(a, b) => switch (a, b) {{ | (Some(x), Some(y)) => Some({T}.mix(x, y)) | (Some(_), None) => a | _ => b }}",
                        lambda ts, a, b: (1, c("mix")(ts, a[1], b[1])) if a[0] and b[0] else a if a[0] else b),
                "turn": (f"(o, n) => o->Option.map(x => {T}.turn(x, n + {k}))",
                         lambda ts, o, n: (1, c("turn")(ts, o[1], n + k)) if o[0] else o),
                "make": (f"n => if n % 3 == 0 {{ None }} else {{ Some({T}.make(n + {k})) }}",
                         lambda ts, n: (0,) if n % 3 == 0 else (1, c("make")(ts, n + k))),
                "zero": (f"() => Some({T}.zero())", lambda ts: (1, c("zero")(ts))),
                "parts": (f"o => switch o {{ | Some(x) => {T}.parts(x)->Array.map(y => Some(y)) | None => [None] }}",
                          lambda ts, o: tuple((1, y) for y in c("parts")(ts, o[1])) if o[0] else (o,)),
            }
        elif head == "array":
            ways = {
                "text": (f"xs => clip(`{tag}${{xs->Array.map({T}.text)->Array.join(\",\")}}`)",
                         lambda ts, xs: clip(tag + ",".join(c("text")(ts, x) for x in xs))),
                "size": (f"xs => xs->Array.reduce({k}, (n, x) => (n + {T}.size(x)) % 1000)",
                         lambda ts, xs: wrap(k + sum(c("size")(ts, x) for x in xs))),
                "mix": ("(a, b) => Array.slice(Array.concat(a, b), 0, 3)", lambda ts, a, b: (a + b)[:3]),
                "turn": (f"(xs, n) => xs->Array.map({T}.turn(_, n))",
                         lambda ts, xs, n: tuple(c("turn")(ts, x, n) for x in xs)),
                "make": (f"n => if n % 4 == 0 {{ [] }} else {{ [{T}.make(n), {T}.make(n + {k})] }}",
                         lambda ts, n: () if n % 4 == 0 else (c("make")(ts, n), c("make")(ts, n + k))),
                "zero": (f"() => [{T}.zero()]", lambda ts: (c("zero")(ts),)),
                "parts": ("xs => [xs, []]", lambda ts, xs: (xs, ())),
            }
        elif head == "tuple":
            ways = {
                "text": (f"((a, b)) => clip(`{tag}${{{T}.text(b)}}{more('a')}${{{T}.text(a)}}`)",
                         lambda ts, x: clip(tag + c("text", 1)(ts, x[1]) + more_does(ts, x[0]) + c("text")(ts, x[0]))),
                "size": (f"((a, b)) => ({T}.size(a) * {k} + {T}.size(b)) % 1000",
                         lambda ts, x: wrap(c("size")(ts, x[0]) * k + c("size", 1)(ts, x[1]))),
                "mix": (f"((a, b), (c, d)) => ({T}.mix(a, c), {T}.mix(d, b))",
                        lambda ts, x, y: (c("mix")(ts, x[0], y[0]), c("mix", 1)(ts, y[1], x[1]))),
                "turn": (f"((a, b), n) => ({T}.turn(a, n), {T}.turn(b, {k}))",
                         lambda ts, x, n: (c("turn")(ts, x[0], n), c("turn", 1)(ts, x[1], k))),
                "make": (f"n => ({T}.make(n), {T}.make(n + {k}))",
                         lambda ts, n: (c("make")(ts, n), make2(ts, n + k))),
                "zero": (f"() => ({T}.zero(), {T}.zero())",
                         lambda ts: (c("zero")(ts), c("zero", 1)(ts))),
                "parts": ("x => [x]", lambda ts, x: (x,)),
            }
        elif head == "result":
            ways = {
                "text": (f"r => switch r {{ | Ok(x) => clip(`{tag}${{{T}.text(x)}}`) | Error(e) => clip(`${{{T}.text(e)}}{tag}`) }}",
                         lambda ts, r: clip(c("text", 1)(ts, r[1]) + tag if r[0] else tag + c("text")(ts, r[1]))),
                "size": (f"r => switch r {{ | Ok(x) => {T}.size(x) | Error(e) => ({T}.size(e) + {k}) % 1000 }}",
                         lambda ts, r: wrap(c("size", 1)(ts, r[1]) + k) if r[0] else c("size")(ts, r[1])),
                "mix": (f"(a, b) => switch (a, b) {{ | (Ok(x), Ok(y)) => Ok({T}.mix(x, y)) | (Error(x), Error(y)) => Error({T}.mix(y, x)) | _ => a }}",
                        lambda ts, a, b: a if a[0] != b[0] else (
                            (1, c("mix", 1)(ts, b[1], a[1])) if a[0] else (0, c("mix")(ts, a[1], b[1])))),
                "turn": (f"(r, n) => switch r {{ | Ok(x) => Ok({T}.turn(x, n)) | Error(e) => Error({T}.turn(e, {k})) }}",
                         lambda ts, r, n: (r[0], c("turn", 1)(ts, r[1], k) if r[0] else c("turn")(ts, r[1], n))),
                "make": (f"n => if n % 2 == 0 {{ Ok({T}.make(n)) }} else {{ Error({T}.make({k})) }}",
                         lambda ts, n: (0, c("make")(ts, n)) if n % 2 == 0 else (1, make2(ts, k))),
                "zero": (f"() => Error({T}.zero())", lambda ts: (1, c("zero", 1)(ts))),
                "parts": ("r => [r, r]", lambda ts, r: (r, r)),
            }
        elif head == "box":
            ways = {
                "text": (f"b => clip(`{tag}${{b.tag}}${{{T}.text(b.item)}}{more('b.item')}`)",
                         lambda ts, b: clip(f"{tag}{b[1]}" + c("text")(ts, b[0]) + more_does(ts, b[0]))),
                "size": (f"b => ({T}.size(b.item) + b.tag) % 1000",
                         lambda ts, b: wrap(c("size")(ts, b[0]) + b[1])),
                "mix": (f"(a, b) => {{...a, item: {T}.mix(a.item, b.item)}}",
                        lambda ts, a, b: (c("mix")(ts, a[0], b[0]), a[1])),
                "turn": (f"(b, n) => {{item: {T}.turn(b.item, n), tag: (b.tag + {k}) % 1000}}",
                         lambda ts, b, n: (c("turn")(ts, b[0], n), wrap(b[1] + k))),
                "make": (f"n => {{item: {T}.make(n), tag: n % {k + 1}}}",
                         lambda ts, n: (c("make")(ts, n), n % (k + 1))),
                "zero": (f"() => {{item: {T}.zero(), tag: {k}}}", lambda ts: (c("zero")(ts), k)),
                "parts": (f"b => {T}.parts(b.item)->Array.map(item => {{item, tag: {k}}})",
                          lambda ts, b: tuple((x, k) for x in c("parts")(ts, b[0]))),
            }
        elif head == "either":
            ways = {
                "text": (f"e => switch e {{ | One(a) => clip(`{tag}${{{T}.text(a)}}`) | Two(b) => {T}.text(b) | Both(a, b) => clip(`${{{T}.text(a)}}{tag}${{{T}.text(b)}}`) }}",
                         lambda ts, e: clip(tag + c("text")(ts, e[1])) if e[0] == 0 else c("text", 1)(ts, e[1]) if e[0] == 1
                         else clip(c("text")(ts, e[1]) + tag + c("text", 1)(ts, e[2]))),
                "size": (f"e => switch e {{ | One(a) | Both(a, _) => {T}.size(a) | Two(b) => ({T}.size(b) + {k}) % 1000 }}",
                         lambda ts, e: wrap(c("size", 1)(ts, e[1]) + k) if e[0] == 1 else c("size")(ts, e[1])),
                "mix": (f"(a, b) => switch (a, b) {{ | (One(x), One(y)) => One({T}.mix(x, y)) | (One(x), Two(y)) => Both(x, y) | _ => b }}",
                        lambda ts, a, b: (0, c("mix")(ts, a[1], b[1])) if a[0] == b[0] == 0
                        else (2, a[1], b[1]) if (a[0], b[0]) == (0, 1) else b),
                "turn": (f"(e, n) => switch e {{ | Both(a, b) => Both({T}.turn(a, n), {T}.turn(b, n)) | _ => e }}",
                         lambda ts, e, n: (2, c("turn")(ts, e[1], n), c("turn", 1)(ts, e[2], n)) if e[0] == 2 else e),
                "make": (f"n => switch n % 3 {{ | 0 => One({T}.make(n)) | 1 => Two({T}.make(n)) | _ => Both({T}.make({k}), {T}.make(n)) }}",
                         lambda ts, n: (0, c("make")(ts, n)) if n % 3 == 0 else (1, make2(ts, n)) if n % 3 == 1
                         else (2, c("make")(ts, k), make2(ts, n))),
                "zero": (f"() => Two({T}.zero())", lambda ts: (1, c("zero", 1)(ts))),
                "parts": ("e => [e]", lambda ts, e: (e,)),
            }
        else:
            ways = {
                "text": (f"t => switch t {{ | Leaf => \"{tag}\" | Node(l, x, r) => clip(`${{{T}.text(l)}}${{{T}.text(x)}}${{{T}.text(r)}}`) }}",
                         lambda ts, t: self.tree_text(T, ts, pattern, t, tag)),
                "size": (f"t => switch t {{ | Leaf => {k} | Node(l, x, r) => ({T}.size(l) + {T}.size(x) + {T}.size(r)) % 1000 }}",
                         lambda ts, t: self.tree_size(T, ts, pattern, t, k)),
                "mix": (f"(a, b) => switch a {{ | Leaf => b | Node(l, x, _) => Node(l, x, Leaf) }}",
                        lambda ts, a, b: (1, a[1], a[2], (0,)) if a[0] else b),
                "turn": (f"(t, n) => switch t {{ | Leaf => Leaf | Node(l, x, r) => Node(r, {T}.turn(x, n), l) }}",
                         lambda ts, t, n: (1, t[3], c("turn")(ts, t[2], n), t[1]) if t[0] else t),
                "make": (f"n => if n % 2 == 0 {{ Leaf }} else {{ Node(Leaf, {T}.make(n), Leaf) }}",
                         lambda ts, n: (1, (0,), c("make")(ts, n), (0,)) if n % 2 else (0,)),
                "zero": (f"() => Node(Leaf, {T}.zero(), Leaf)", lambda ts: (1, (0,), c("zero")(ts), (0,))),
                "parts": ("t => switch t { | Leaf => [] | Node(l, _, r) => [l, r] }",
                          lambda ts, t: (t[1], t[3]) if t[0] else ()),
            }
        self.fill(impl, ways)
        return impl

    def tree_text(self, trait, types, pattern, t, tag):
        if not t[0]:
            return tag
        whole, item = put(pattern, types), put(pattern[1], types)
        return clip(self.do(trait, "text", whole, t[1]) + self.do(trait, "text", item, t[2])
                    + self.do(trait, "text", whole, t[3]))

    def tree_size(self, trait, types, pattern, t, k):
        if not t[0]:
            return k
        whole, item = put(pattern, types), put(pattern[1], types)
        return (self.do(trait, "size", whole, t[1]) + self.do(trait, "size", item, t[2])
                + self.do(trait, "size", whole, t[3])) % 1000

    def fixed_impl(self, trait, pattern):
        """One that does not look at what is inside."""
        needs = [(v, trait) for v in sorted(variables(pattern)) if random.random() < .5]
        impl = Impl(trait, pattern, needs)
        k, tag = random.randrange(100), random.choice("efgh")
        value, made = self.simple(pattern, k)
        self.fill(impl, {
            "text": (f"_ => \"{tag}{k}\"", lambda _, x: f"{tag}{k}"),
            "size": (f"_ => {k}", lambda _, x: k),
            "mix": ("(_, b) => b", lambda _, a, b: b),
            "turn": ("(a, _) => a", lambda _, a, n: a),
            "make": (f"_ => {value}", lambda _, n: made),
            "zero": (f"() => {value}", lambda _: made),
            "parts": ("x => [x, x, x]", lambda _, x: (x, x, x)),
        } if value else {
            "text": (f"_ => \"{tag}{k}\"", lambda _, x: f"{tag}{k}"),
            "size": (f"_ => {k}", lambda _, x: k),
            "mix": ("(_, b) => b", lambda _, a, b: b),
            "turn": ("(a, _) => a", lambda _, a, n: a),
            "make": ("n => panic(`no ${n}`)", None),
            "zero": ("() => panic(\"no zero\")", None),
            "parts": ("x => [x, x, x]", lambda _, x: (x, x, x)),
        })
        return impl

    def simple(self, t, k):
        """A value of `t` where its type is known, without one of `'a`."""
        name, *args = t
        if name == "option":
            return "None", (0,)
        if name == "array":
            return "[]", ()
        if name == "tree":
            return "Leaf", (0,)
        if name in ("int", "string", "bool"):
            x = {"int": k, "string": f"s{k}", "bool": k % 2 == 0}[name]
            return inside(t, x), x
        found = [self.simple(arg, k) for arg in args] if name != "var" else [(None, None)]
        texts, values = [text for text, _ in found], tuple(x for _, x in found)
        if name == "either" and texts[0]:
            return f"One({texts[0]})", (0, values[0])
        if name == "result" and texts[0]:
            return f"Ok({texts[0]})", (0, values[0])
        if None in texts:
            return None, None
        return (f"({', '.join(texts)})", values) if name == "tuple" else (
            f"{{item: {texts[0]}, tag: {k}}}", (values[0], k))

    # What the types have.

    def find(self, trait, t):
        """The impl for `t`, and what its variables are there."""
        for impl in self.impls:
            types = {}
            if impl.trait == trait and match(impl.pattern, t, types):
                return impl, types
        return None, None

    def needs(self, trait, t):
        """What the variables in `t` need for `t` to have `trait`, or None."""
        if trait in ("Eq", "Ord", "Show"):
            return {(v, trait) for v in variables(t)}
        if t[0] == "var":
            return {(t, trait)}
        impl, types = self.find(trait, t)
        # A trait that is only there for some types says nothing of `'a`.
        if not impl:
            return None
        found = set()
        for v, other in impl.needs:
            more = self.needs(other, types[v])
            if more is None:
                return None
            found |= more
        return found

    def do(self, trait, op, t, *args):
        """What the operation gives for the type `t`, without variables."""
        impl, types = self.find(trait, t)
        does = impl.does[op]
        if does is None:
            raise Unknown
        return does(types, *args)

    def image(self, t):
        """What `Into` takes `t` to, and how."""
        for pattern, to, _, does in self.into:
            types = {}
            if match(pattern, t, types):
                return put(to, types), does
        return None, None

    # The generic functions.

    def function(self, home):
        f = Function(f"f{len(self.functions)}", home)
        if random.random() < .5:
            f.vars = [A, B]
        f.written = random.random() < .5
        for v in f.vars:
            f.params.append((f"p{len(f.params)}", v))
        known = [t for t in ARGS if home != "kit" or t in IN_KIT]
        for _ in range(random.randint(0, 3)):
            head = random.choice(known + ["int"])
            args = [random.choice(f.vars + [("int",), ("string",)]) for _ in range(ARGS.get(head, 0))]
            f.params.append((f"p{len(f.params)}", (head, *args)))
        f.result = random.choice([("string",), ("int",), ("bool",), A, A, random.choice(f.params)[1],
                                  ("option", A), ("array", A), ("tuple", A, f.vars[-1])])
        body = Expression(self, f, home)
        text, f.does = body.make(f.result, list(f.params), 4)
        params = ", ".join(f"{name}: {written(t)}" if f.written else name for name, t in f.params)
        where = ", ".join(f"{written(v)}: {t}" for v, t in sorted(f.bounds))
        f.text = (f"let {f.name} = ({params})"
                  + (f": {written(f.result)}" + (f" where {where}" if where else "") if f.written else "")
                  + f" => {text}\n")
        self.functions.append(f)
        return f

    def files(self):
        """The modules' texts, and what the program prints."""
        kit = [f"pub trait {name} = {{\n  " + "\n  ".join(
            f"let {op}: {OPERATIONS[op]}" for op in ops) + "\n}\n" for name, ops in self.traits.items()]
        kit += ["pub trait Into<'k> = { let into: self => 'k }\n", HELPERS]
        kit += [impl.text() for impl in self.impls if impl.pattern[0] in IN_KIT and
                names(impl.pattern) <= IN_KIT]
        kit += [f"impl Into<{written(to)}> for {written(t)} = {{ let into = {text} }}\n"
                for t, to, text, _ in self.into]
        shapes = [SHAPES] + [impl.text() for impl in self.impls
                             if not names(impl.pattern) <= IN_KIT]
        kit += ["pub " + self.function("kit").text for _ in range(4)]
        shapes += ["pub " + self.function("shapes").text for _ in range(4)]
        main = ["open Kit", "open Shapes", ""] + [self.function("main").text for _ in range(5)]
        lines, printed = [], []
        for f in self.functions:
            for _ in range(3):
                found = self.call(f)
                if found:
                    text, value = found
                    if random.random() < .2:
                        self.fresh += 1
                        main.append(f"let kept{self.fresh} = {text}")
                        text = f"kept{self.fresh}"
                    lines.append(f"  Console.log(`{f.name} ${{{text}}}`)")
                    printed.append(f"{f.name} {value}\n")
        main += ["", "pub let main = (_args: array<string>): result<unit, Error.t> => {",
                 *lines, "  Ok()", "}", ""]
        return "\n".join(kit), "\n".join(shapes), "\n".join(main), "".join(printed)

    def concrete(self, depth=2):
        if depth == 0 or random.random() < .45:
            return random.choice(BASE)
        head = random.choice(list(ARGS))
        return (head, *(self.concrete(depth - 1) for _ in range(ARGS[head])))

    def call(self, f):
        """A call of `f` at types that have what it needs."""
        for _ in range(40):
            types = {v: self.concrete() for v in f.vars}
            if any(self.needs(trait, types[v]) is None for v, trait in f.bounds):
                continue
            env, texts = {}, []
            for name, t in f.params:
                text, env[name] = self.literal(put(t, types))
                texts.append(text)
            try:
                value = f.does(env, types)
            except Unknown:
                continue
            return f"{f.name}({', '.join(texts)})", shown(put(f.result, types), value)
        return None

    def literal(self, t, small=False):
        """An expression of the type `t`, wherever it is, and its value."""
        name, *args = t
        if name == "int":
            x = random.randrange(100)
            return str(x), x
        if name == "string":
            x = random.choice(["", "a", "bc", "a longer text"])
            return f'"{x}"', x
        if name == "bool":
            x = random.random() < .5
            return str(x).lower(), x
        if name == "money":
            x = random.randrange(100)
            return f"money({x})", x
        given = [self.literal(arg) for arg in args]
        texts, values = [text for text, _ in given], [x for _, x in given]
        if name == "option":
            return random.choice([(f"noneOf({texts[0]})", (0,)), (f"Some({texts[0]})", (1, values[0]))])
        if name == "array":
            return random.choice([(f"emptyOf({texts[0]})", ()), (f"[{texts[0]}]", (values[0],)),
                                  (f"[{texts[0]}, {texts[0]}]", (values[0],) * 2)])
        if name == "tuple":
            return f"({', '.join(texts)})", tuple(values)
        if name == "box":
            return f"boxOf({texts[0]}, 5)", (values[0], 5)
        if name == "tree":
            return random.choice([(f"leafOf({texts[0]})", (0,)),
                                  (f"nodeOf({texts[0]})", (1, (0,), values[0], (0,)))])
        way = random.randrange(2 if name == "result" else 3)
        makes = {"result": ["okOf", "errorOf"], "either": ["oneOf", "twoOf", "bothOf"]}[name][way]
        return f"{makes}({', '.join(texts)})", (way, *(values if way == 2 else [values[way]]))


class Unknown(Exception):
    """An operation that panics."""


class Expression:
    """Makes the body of one function. Each piece is its text and what it
    gives for the values and the types of the variables."""

    def __init__(self, program, function, home):
        self.p, self.f, self.home = program, function, home

    def name(self):
        self.p.fresh += 1
        return f"v{self.p.fresh}"

    def has(self, trait, t):
        """Whether `t` can have `trait`, which its variables then need."""
        if t[0] != "var" and self.home == "kit" and trait in self.p.traits:
            # In `Kit` an impl for a type that holds one of `Shapes` is not
            # there yet, but nothing there is of such a type.
            impl, _ = self.p.find(trait, t)
            if impl and not names(impl.pattern) <= IN_KIT:
                return False
        found = self.p.needs(trait, t)
        if found is None:
            return False
        if t[0] != "var" and trait in self.p.traits:
            # An impl for `option<int>` only: what the option holds has to be
            # known where the trait is asked for.
            impl, _ = self.p.find(trait, t)
            if len(set(impl.pattern[1:])) < len(impl.pattern[1:]) or any(
                    arg[0] != "var" for arg in impl.pattern[1:]):
                self.f.written = True
        self.f.bounds |= found
        return True

    def var(self, t, scope):
        found = [name for name, of in scope if of == t]
        if found:
            name = random.choice(found)
            return name, lambda env, types: env[name]
        return None

    def made(self, t, scope, text, does):
        """`text`, which could be of any type, at the type `t`; None where
        nothing can say so."""
        var = self.var(t, scope)
        if var and random.random() < .5:
            return f"same({var[0]}, {text})", does
        if self.f.written or not variables(t):
            v = self.name()
            return f"{{\nlet {v}: {written(t)} = {text}\n{v}\n}}", does
        return (f"same({var[0]}, {text})", does) if var else None

    def operand(self, scope, op):
        """A type and a trait that has `op` for it."""
        traits = [t for t, ops in self.p.traits.items() if op in ops]
        types = [t for _, t in scope]
        types += [random.choice([("option", t), ("array", t), ("tuple", t, random.choice(types))])
                  for t in types if len(str(t)) < 60]
        for _ in range(6):
            if traits:
                trait, t = random.choice(traits), random.choice(types)
                if self.has(trait, t):
                    return trait, t
        return None, None

    def make(self, t, scope, deep):
        """An expression of the type `t`."""
        var = self.var(t, scope)
        if var and (deep <= 0 or random.random() < .25):
            return var
        if deep > 0:
            ways = [self.operation, self.operation, self.call, self.choice, self.local,
                    self.taken, self.by_into]
            random.shuffle(ways)
            for way in ways[:4]:
                found = way(t, scope, deep - 1)
                if found:
                    return found
        return var or self.build(t, scope, deep - 1)

    def build(self, t, scope, deep):
        """A value of `t`, made from those of what it is made of."""
        name, *args = t
        if name == "var":
            return self.var(t, scope)
        if name == "string":
            return self.string(scope, deep)
        if name == "int":
            a, b, k = self.number(scope, deep), self.number(scope, 0), random.randrange(100)
            return random.choice([
                (str(k), lambda env, types: k),
                (f"(({a[0]} + {b[0]} * {k}) % 1000)",
                 lambda env, types: (a[1](env, types) + b[1](env, types) * k) % 1000)])
        if name == "bool":
            return self.truth(scope, deep)
        if name == "money":
            n, n_does = self.number(scope, deep)
            return f"money({n})", n_does
        parts = [self.make(arg, scope, deep) for arg in args]
        texts, does = [text for text, _ in parts], [d for _, d in parts]
        # What is not in the value is worked out too, as Hex does.
        all_of = lambda pick: lambda env, types: pick([d(env, types) for d in does])
        first = lambda *ds: lambda env, types: tuple(d(env, types) for d in ds)
        if name == "option":
            return random.choice([
                (f"Some({texts[0]})", all_of(lambda xs: (1, xs[0]))),
                (f"noneOf({texts[0]})", all_of(lambda _: (0,)))])
        if name == "array":
            return random.choice([(f"[{texts[0]}]", first(does[0])),
                                  (f"[{texts[0]}, {texts[0]}]", first(does[0], does[0])),
                                  (f"emptyOf({texts[0]})", all_of(lambda _: ()))])
        if name == "tuple":
            return f"({', '.join(texts)})", first(*does)
        if name == "box":
            n, n_does = self.number(scope, 0)
            return f"boxOf({texts[0]}, {n})", first(does[0], n_does)
        if name == "tree":
            return random.choice([
                (f"leafOf({texts[0]})", all_of(lambda _: (0,))),
                (f"nodeOf({texts[0]})", all_of(lambda xs: (1, (0,), xs[0], (0,))))])
        way = random.randrange(2 if name == "result" else 3)
        makes = {"result": ["okOf", "errorOf"], "either": ["oneOf", "twoOf", "bothOf"]}[name][way]
        return f"{makes}({', '.join(texts)})", all_of(
            lambda xs: (way, *(xs if way == 2 else [xs[way]])))

    def number(self, scope, deep):
        return self.make(("int",), scope, deep) if deep > 0 else (
            self.var(("int",), scope) or ("7", lambda env, types: 7))

    def string(self, scope, deep):
        """A text that shows a value, or two texts."""
        t = random.choice(scope)[1]
        self.has("Show", t)
        a = self.make(t, scope, deep)
        b = self.var(("string",), scope) or ('"-"', lambda env, types: "-")
        return (f"clip(`${{{a[0]}}}${{{b[0]}}}`)", lambda env, types: clip(
            shown(put(t, types), a[1](env, types)) + b[1](env, types)))

    def truth(self, scope, deep):
        t = random.choice(scope)[1]
        a, b = self.make(t, scope, deep), self.make(t, scope, deep)
        op = random.choice(["==", "!=", "<", ">="])
        self.has("Eq" if op in ("==", "!=") else "Ord", t)
        does = {"==": lambda x, y: x == y, "!=": lambda x, y: x != y,
                "<": lambda x, y: x < y, ">=": lambda x, y: x >= y}[op]
        return (f"({a[0]} {op} {b[0]})",
                lambda env, types: does(a[1](env, types), b[1](env, types)))

    def operation(self, t, scope, deep):
        """One of a trait that gives a `t`."""
        do = self.p.do
        if t in (("string",), ("int",)) and random.random() < .7:
            op = "text" if t == ("string",) else "size"
            trait, on = self.operand(scope, op)
            if not trait:
                return None
            if random.random() < .3:
                # As a value, for each element.
                xs, xs_does = self.make(("array", on), scope, deep)
                if op == "text":
                    return (f"clip({xs}->Array.map({trait}.text)->Array.join(\"+\"))",
                            lambda env, types: clip("+".join(
                                do(trait, "text", put(on, types), x) for x in xs_does(env, types))))
            x, x_does = self.make(on, scope, deep)
            return (f"{trait}.{op}({x})",
                    lambda env, types: do(trait, op, put(on, types), x_does(env, types)))
        op = random.choice(["mix", "mix", "turn", "make", "zero", "parts"])
        traits = [trait for trait, ops in self.p.traits.items() if op in ops]
        before = set(self.f.bounds)
        trait = random.choice(traits) if traits else None
        if not trait or not self.has(trait, t):
            return None
        at = lambda types: put(t, types)
        if op in ("make", "zero"):
            n, n_does = self.number(scope, deep)
            found = self.made(t, scope, f"{trait}.make({n})", lambda env, types: do(
                trait, "make", at(types), n_does(env, types))) if op == "make" else self.made(
                t, scope, f"{trait}.zero()", lambda env, types: do(trait, "zero", at(types)))
            if not found:
                self.f.bounds = before
            return found
        x, x_does = self.make(t, scope, deep)
        if op == "mix":
            y, y_does = self.make(t, scope, deep - 1)
            return (f"{trait}.mix({x}, {y})", lambda env, types: do(
                trait, "mix", at(types), x_does(env, types), y_does(env, types)))
        if op == "turn":
            n, n_does = self.number(scope, deep - 1)
            return (f"{trait}.turn({x}, {n})", lambda env, types: do(
                trait, "turn", at(types), x_does(env, types), n_does(env, types)))
        i = random.randrange(3)
        y, y_does = self.make(t, scope, deep - 1)

        def part(env, types):
            found = do(trait, "parts", at(types), x_does(env, types))
            return found[i] if i < len(found) else y_does(env, types)
        return f"({trait}.parts({x})[{i}] ?? {y})", part

    def call(self, t, scope, deep):
        """A call of a function made before."""
        order = {"kit": 0, "shapes": 1, "main": 2}
        known = [g for g in self.p.functions if order[g.home] <= order[self.home]]
        random.shuffle(known)
        for g in known[:4]:
            types = {}
            if not match(g.result, t, types):
                continue
            for v in g.vars:
                types.setdefault(v, random.choice(scope)[1])
            before = set(self.f.bounds)
            if not all(self.has(trait, types[v]) for v, trait in sorted(g.bounds)):
                self.f.bounds = before
                continue
            given = [self.make(put(of, types), scope, deep - 1) for _, of in g.params]

            def does(env, outer, g=g):
                return g.does({name: d(env, outer) for (name, _), (_, d) in zip(g.params, given)},
                              {v: put(of, outer) for v, of in types.items()})
            return f"{g.name}({', '.join(text for text, _ in given)})", does
        return None

    def choice(self, t, scope, deep):
        cond, holds = self.truth(scope, deep - 1)
        a, b = self.make(t, scope, deep), self.make(t, scope, deep)
        return (f"(if {cond} {{ {a[0]} }} else {{ {b[0]} }})",
                lambda env, types: (a if holds(env, types) else b)[1](env, types))

    def local(self, t, scope, deep):
        """A generic function inside the function, used at two types."""
        g, x = self.name(), self.name()
        a, a_does = self.make(t, scope, deep)
        other = random.choice(scope)[1]
        b, b_does = self.make(other, scope, deep - 1)
        way = random.randrange(3)
        body = [f"[{x}]", f"Some({x})", f"({x}, {len(b)})"][way]
        take = [f"({g}({a})[0] ?? {a})", f"({g}({a}) ?? {a})",
                f"{{ let (y, _) = {g}({a})\ny }}"][way]
        self.has("Eq", other)

        def does(env, types):
            b_does(env, types)
            return a_does(env, types)
        return f"{{\nlet {g} = {x} => {body}\nlet _ = {g}({b}) == {g}({b})\n{take}\n}}", does

    def taken(self, t, scope, deep):
        """What an option, an array or a variant in scope holds."""
        found = [(name, of) for name, of in scope if of[0] in ("option", "array", "tuple", "either")
                 and t in of[1:]]
        if not found:
            return None
        name, of = random.choice(found)
        y, y_does = self.make(t, scope, deep)
        i = of[1:].index(t)
        if of[0] == "option":
            v = self.name()
            z, z_does = self.make(t, scope + [(v, t)], deep)
            return (f"(switch {name} {{\n| Some({v}) => {z}\n| None => {y}\n}})",
                    lambda env, types: z_does({**env, v: env[name][1]}, types) if env[name][0]
                    else y_does(env, types))
        if of[0] == "array":
            return (f"({name}[0] ?? {y})",
                    lambda env, types: env[name][0] if env[name] else y_does(env, types))
        if of[0] == "tuple":
            v = self.name()
            pattern = f"({v}, _)" if i == 0 else f"(_, {v})"
            return f"{{\nlet {pattern} = {name}\n{v}\n}}", lambda env, types: env[name][i]
        if self.home == "kit":
            return None
        v = self.name()
        return (f"(switch {name} {{\n| {['One', 'Two'][i]}({v}) => {v}\n| _ => {y}\n}})",
                lambda env, types: env[name][1] if env[name][0] == i else y_does(env, types))

    def by_into(self, t, scope, deep):
        """What `Into` gives of a type that it takes to `t`."""
        froms = [of for of in {of for _, of in scope} | {("int",), ("string",)}
                 if self.p.image(of)[0] == t]
        if not froms:
            return None
        of = random.choice(sorted(froms))
        x, x_does = self.make(of, scope, deep)
        does = self.p.image(of)[1]
        return f"Into.into({x})", lambda env, types: does(x_does(env, types))


def check(seed, trial):
    kit, shapes, main, expected = Program(seed).files()
    (trial.folder / "Kit.hex").write_text(kit)
    (trial.folder / "Shapes.hex").write_text(shapes)
    return trial.prints(main, expected)
