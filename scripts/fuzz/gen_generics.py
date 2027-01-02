"""The same code at random types, for scripts/fuzz/fuzz.py.

What a function of `'a` does cannot depend on the type (reference, section
5): the code below stores, moves, sorts, sends and compares three values in
every container there is, and has to print the same three values whatever
their type is, from an `i8` to an option of a tuple with a closure's record.
A size, a tag or a reference count that is wrong at one type shows as an
output that differs, as a crash or as a leak.

Each step is a function: one with a type variable, or the same text with the
type written in its place, which the compiler sees as other code.
"""
import random

# Three values of each type, the smallest first: how it is written, and how
# it is shown inside an array.
SCALARS = {
    "i8": ["(-128i8)", "0i8", "127i8"],
    "i16": ["(-32768i16)", "(-1i16)", "32767i16"],
    "i32": ["(-2147483648i32)", "7i32", "2147483647i32"],
    "i64": ["(-9i64)", "0i64", "9223372036854775807i64"],
    "i128": ["(-9i128)", "1i128", "170141183460469231731687303715884105727i128"],
    "u8": ["0u8", "128u8", "255u8"],
    "u16": ["0u16", "32768u16", "65535u16"],
    "u32": ["0u32", "2147483648u32", "4294967295u32"],
    "u64": ["0u64", "9223372036854775808u64", "18446744073709551615u64"],
    "u128": ["0u128", "1u128", "340282366920938463463374607431768211455u128"],
    "int": ["(-9223372036854775807)", "0", "9223372036854775807"],
    "float": ["(-1.5)", "0.25", "Float.nan"],
    "f32": ["(-1.5f32)", "0.25f32", "2.5f32"],
    "char": ["'a'", "'é'", "'👍'"],
    "string": ['""', '"short"', '"text that is too long to be inside the value"'],
    "bytes": ["Bytes.fromArray([1u8])", "Bytes.fromArray([1u8, 2u8])", "Bytes.fromArray([2u8])"],
}


class Zoo:
    """Makes types, and the declarations they need. A type is (text, three
    values as they are written, the same as they are shown)."""

    def __init__(self):
        self.declarations = []

    def scalar(self):
        name = random.choice([name for name in SCALARS if name != "bytes"])
        shown = [value.strip("()") for value in SCALARS[name]]
        if name not in ("char", "string", "int", "float"):
            shown = [value.removesuffix(name) for value in shown]
        return name, SCALARS[name], [{"Float.nan": "NaN"}.get(value, value) for value in shown]

    def any(self, depth=2):
        if depth == 0 or random.random() < .15:
            return self.scalar()
        return random.choice([
            self.option, self.nested_option, self.array, self.tuple, self.unit_pair, self.result,
            self.record, self.optional_field, self.generic_record, self.enum, self.variant,
            self.record_payload, self.tree, self.alias, self.booleans, self.wide])(depth - 1)

    def declare(self, prefix, body, rec=""):
        name = f"{prefix}{len(self.declarations)}"
        self.declarations.append(f"type {rec}{name} = {body.replace('$', name)}")
        return name

    def option(self, depth):
        t, made, shown = self.any(depth)
        return (f"option<{t}>", ["None", f"Some({made[0]})", f"Some({made[2]})"],
                ["None", f"Some({shown[0]})", f"Some({shown[2]})"])

    def nested_option(self, depth):
        t, made, shown = self.any(depth)
        return (f"option<option<{t}>>", ["None", "Some(None)", f"Some(Some({made[1]}))"],
                ["None", "Some(None)", f"Some(Some({shown[1]}))"])

    def array(self, depth):
        t, made, shown = self.any(depth)
        return (f"array<{t}>", ["[]", f"[{made[1]}, {made[0]}]", f"[{made[2]}]"],
                ["[]", f"[{shown[1]}, {shown[0]}]", f"[{shown[2]}]"])

    def tuple(self, depth):
        (t, made, shown), (u, more, seen) = self.any(depth), self.any(depth)
        return (f"({t}, {u})",
                [f"({made[0]}, {more[2]})", f"({made[1]}, {more[0]})", f"({made[1]}, {more[1]})"],
                [f"({shown[0]}, {seen[2]})", f"({shown[1]}, {seen[0]})",
                 f"({shown[1]}, {seen[1]})"])

    def unit_pair(self, depth):
        t, made, shown = self.any(depth)
        return (f"(unit, {t}, bool)", [f"((), {value}, true)" for value in made],
                [f"((), {value}, true)" for value in shown])

    def result(self, depth):
        (t, made, shown), (u, more, seen) = self.any(depth), self.any(depth)
        return (f"result<{t}, {u}>", [f"Ok({made[0]})", f"Ok({made[1]})", f"Error({more[0]})"],
                [f"Ok({shown[0]})", f"Ok({shown[1]})", f"Error({seen[0]})"])

    def record(self, depth):
        (t, made, shown), (u, more, seen) = self.any(depth), self.any(depth)
        name = self.declare("r", f"{{$a: {t}, mut $b: u8, mut $c: {u}}}")

        def text(a, b, c):
            return f"{{{name}a: {a}, {name}b: {b}, {name}c: {c}}}"
        return (name, [text(made[0], "9u8", more[0]), text(made[1], "1u8", more[1]),
                       text(made[1], "2u8", more[0])],
                [text(shown[0], "9", seen[0]), text(shown[1], "1", seen[1]),
                 text(shown[1], "2", seen[0])])

    def optional_field(self, depth):
        t, made, shown = self.any(depth)
        name = self.declare("o", f"{{$a?: {t}, $b: bool}}")
        return (name, [f"{{{name}b: true}}", f"{{{name}a: {made[0]}, {name}b: false}}",
                       f"{{{name}a: {made[1]}, {name}b: false}}"],
                [f"{{{name}a: None, {name}b: true}}",
                 f"{{{name}a: Some({shown[0]}), {name}b: false}}",
                 f"{{{name}a: Some({shown[1]}), {name}b: false}}"])

    def generic_record(self, depth):
        t, made, shown = self.any(depth)
        name = self.declare("g", "{$x: 'a, $y: option<'a>}").replace("<'a>", "")
        self.declarations[-1] = self.declarations[-1].replace(f"type {name}", f"type {name}<'a>")

        def text(values):
            a, b, c = values
            return [f"{{{name}x: {a}, {name}y: None}}", f"{{{name}x: {a}, {name}y: Some({b})}}",
                    f"{{{name}x: {c}, {name}y: Some({a})}}"]
        return f"{name}<{t}>", text(made), text(shown)

    def enum(self, depth):
        names = [f"E{len(self.declarations)}x{i}" for i in range(random.choice([3, 5, 300]))]
        chosen = [names[0], names[len(names) // 2], names[-1]]
        return self.declare("e", " | ".join(names)), chosen, chosen

    def variant(self, depth):
        (t, made, shown), (u, more, seen) = self.any(depth), self.any(depth)
        n = f"V{len(self.declarations)}"
        name = self.declare("v", f"{n}a | {n}b({t}) | {n}c({u}, {t})")
        return (name, [f"{n}a", f"{n}b({made[2]})", f"{n}c({more[1]}, {made[0]})"],
                [f"{n}a", f"{n}b({shown[2]})", f"{n}c({seen[1]}, {shown[0]})"])

    def record_payload(self, depth):
        (t, made, shown), (u, more, seen) = self.any(depth), self.any(depth)
        n = f"P{len(self.declarations)}"
        name = self.declare("p", f"{n}a({{q: {t}, w: {u}}}) | {n}b({t})")
        return (name, [f"{n}a({{q: {made[0]}, w: {more[1]}}})",
                       f"{n}a({{q: {made[1]}, w: {more[0]}}})", f"{n}b({made[0]})"],
                [f"{n}a({{q: {shown[0]}, w: {seen[1]}}})",
                 f"{n}a({{q: {shown[1]}, w: {seen[0]}}})", f"{n}b({shown[0]})"])

    def tree(self, depth):
        t, made, shown = self.any(depth)
        n = f"T{len(self.declarations)}"
        name = self.declare("t", f"{n}l | {n}n($, {t}, array<$>)", "rec ")

        def text(values):
            a, b, _ = values
            low = f"{n}n({n}l, {a}, [])"
            return [f"{n}l", low, f"{n}n({low}, {b}, [{low}, {n}l])"]
        return name, text(made), text(shown)

    def alias(self, depth):
        t, made, shown = self.any(depth)
        return self.declare("a", t), made, shown

    def booleans(self, depth):
        values = ["(false, true)", "(true, false)", "(true, true)"]
        return "(bool, bool)", values, values

    def wide(self, depth):
        t, made, shown = self.any(depth)
        return (f"(u8, i128, u8, {t}, f32, bool)",
                [f"({i}u8, {i}i128, 255u8, {value}, 0.5f32, false)"
                 for i, value in enumerate(made)],
                [f"({i}, {i}, 255, {value}, 0.5, false)" for i, value in enumerate(shown)])


# What each step does with the values `a`, `b` and `c`, and what it prints:
# `{a}` is `a` as it is shown in an array.
STEPS = [
    ("let mut xs = [c]\nxs->Array.push(a)\nxs->Array.push(b)\nxs->Array.sort(compare)\n"
     "Console.log(xs)", "[{a}, {b}, {c}]"),
    ("let xs = [a, b, c]\nlet mut ys = xs\nys[1] = c\nys->Array.reverse\n"
     "Console.log((xs, ys))", "([{a}, {b}, {c}], [{c}, {c}, {a}])"),
    ("let mut xs = [a, b, c]\nlet x = xs->Array.pop\nlet y = xs->Array.shift\n"
     "xs->Array.unshift(c)\nConsole.log((x, y, xs))", "(Some({c}), Some({a}), [{c}, {b}])"),
    ("let mut xs = Array.make(3, a)\nxs->Array.fill(b)\nxs[0] = c\nConsole.log(xs)",
     "[{c}, {b}, {b}]"),
    ("Console.log(([a, b, c]->Array.slice(1, 9), [[a], [], [b, c]]->Array.flat, "
     "[a, b, c]->Array.chunk(2)))", "([{b}, {c}], [{a}, {b}, {c}], [[{a}, {b}], [{c}]])"),
    ("Console.log(([a, b, c]->Array.indexOf(c), [a, b]->Array.includes(c), "
     "[a, b, a]->Array.lastIndexOf(a), [a, b][5], [a, b]->Array.with(1, c)))",
     "(Some(2), false, Some(2), None, Some([{a}, {c}]))"),
    ("Console.log(([a, b]->Array.zip([1u8, 2u8]), [a, b, c]->Array.entries, "
     "[c, b]->Array.flatMap(x => [x, a])))",
     "([({a}, 1), ({b}, 2)], [(0, {a}), (1, {b}), (2, {c})], [{c}, {a}, {b}, {a}])"),
    ("let out = switch [a, b, c] {\n| [x, ...rest] => Some((x, rest))\n| [] => None\n}\n"
     "Console.log(out)", "Some(({a}, [{b}, {c}]))"),
    ("let mut m = Map.make()\nm->Map.set(a, b)\nm->Map.set(b, c)\nm->Map.set(a, c)\n"
     "let old = m\nlet gone = m->Map.delete(b)\n"
     "Console.log((m->Map.entries, old->Map.get(b), m->Map.has(b), gone))",
     "([({a}, {c})], Some({c}), false, true)"),
    ("let mut m = Map.fromEntries([(1, a), (2, b)])\nlet x = m->Map.update(1, c, _ => b)\n"
     "let y = m->Map.update(3, c, x => x)\nConsole.log((x, y, m->Map.values))",
     "({b}, {c}, [{b}, {b}, {c}])"),
    ("let mut s = Set.fromArray([a, b, a, b])\ns->Set.add(c)\nlet d = s->Set.delete(a)\n"
     "Console.log((s->Set.values, d, s->Set.union(Set.fromArray([a]))->Set.size))",
     "([{b}, {c}], true, 3)"),
    ("Console.log((Some(a), Some(Some(b)), Some(None) ?? Some(c), None ?? a, Some(b) ?? c))",
     "(Some({a}), Some(Some({b})), None, {a}, {b})"),
    ("let f = (x, fail): result<'a, 'a> => if fail { Error(x) } else { Ok(x) }\n"
     "let g = (fail): result<('a, 'a), 'a> => Ok((try f(a, false), try f(b, fail)))\n"
     "Console.log([g(false), g(true)])", "[Ok(({a}, {b})), Error({b})]"),
    ("let r: result<'a, 'a> = Error(b)\nlet x = try r catch {\n| y if y == c => a\n| y => y\n}\n"
     "Console.log([x])", "[{b}]"),
    ("let s = Shared.make([a])\nlet x = s->Shared.update(xs => xs->Array.concat([b]))\n"
     "let y = s->Shared.modify((mut xs) => {\nxs->Array.push(c)\nxs->Array.shift\n})\n"
     "Console.log((x, y, s->Shared.get))", "([{a}, {b}], Some({a}), [{b}, {c}])"),
    ("let s = Shared.make(a)\nlet old = s->Shared.get\nlet _ = s->Shared.update(_ => b)\n"
     "let x = s->Shared.modify((mut v) => {\nlet was = v\nv = c\nwas\n})\n"
     "Console.log([old, x, s->Shared.get])", "[{a}, {b}, {c}]"),
    ("let (tx, rx) = Channel.bounded(2)\ntx->Channel.send(a)\ntx->Channel.send(b)\n"
     "Console.log((tx->Channel.trySend(c), rx->Channel.receive, rx->Channel.receive))",
     "(Error(Full), Some({a}), Some({b}))"),
    ("let (tx, rx) = Channel.bounded(1)\nlet _ = Task.both(() => {\n"
     "for x in [a, b, c] { tx->Channel.send(x) }\n}, () => {\n"
     "Console.log([rx->Channel.receive, rx->Channel.receive, rx->Channel.receive])\n})",
     "[Some({a}), Some({b}), Some({c})]"),
    ("Console.log(([c, a]->Task.map(x => (x, b)), Task.both(() => a, () => [c]), "
     "Task.timeout(~ms=60000, () => b)))",
     "([({c}, {b}), ({a}, {b})], ({a}, [{c}]), Ok({b}))"),
    ("let r = Task.isolate(() => {\nlet xs = [a, b]\nif xs->Array.length == 2 { panic(\"no\") }\n"
     "xs\n})\nConsole.log((Task.isolate(() => c), r))",
     '(Ok({c}), Error({{message: "no"}}))'),
    ("let it = [a, b, c]->Iter.fromArray->Iter.filter(x => x != b)->Iter.map(x => (x, b))\n"
     "Console.log((it->Iter.toArray, it->Iter.take(1)->Iter.toArray, it->Iter.find(_ => true)))",
     "([({a}, {b}), ({c}, {b})], [({a}, {b})], Some(({a}, {b})))"),
    ("let mut x = a\nlet mut y = b\nfor i in 1 to 3 {\nlet z = x\nx = y\n"
     "y = if i == 2 { c } else { z }\n}\nConsole.log([x, y])", "[{c}, {a}]"),
    ("let keep = x => () => x\nlet fs = [keep(a), keep(b), () => c]\n"
     "Console.log(fs->Array.map(f => f()))", "[{a}, {b}, {c}]"),
    ("let rec last = (xs: array<'a>, or: 'a): 'a => switch xs {\n| [] => or\n"
     "| [x, ...rest] => last(rest, x)\n}\nConsole.log((last([a, b, c], a), last([], b)))",
     "({c}, {b})"),
    ("Console.log((a == a, a == b, b != c, a < b, b <= b, c > a, compare(b, a), compare(b, c), "
     "[a, b] < [a, c]))", "(true, false, true, true, true, true, 1, -1, true)"),
    ("let x = Arena.scope(() => {\nlet xs = [a, b, c]->Array.map(x => (x, [x]))\n"
     "xs->Array.get(1)\n})\nConsole.log(x)", "Some(({b}, [{b}]))"),
    ("let mut t = (a, 1u8, b)\nlet (x, _, y) = t\nt = (y, 2u8, x)\nConsole.log((t, x))",
     "(({b}, 2, {a}), {a})"),
    ("let r: box<'a> = {held: a, more: [b]}\nlet mut s = r\ns.held = c\ns.more->Array.push(a)\n"
     "let t = {...s, more: []}\nConsole.log((r, s, t))",
     "({{held: {a}, more: [{b}], none: None}}, {{held: {c}, more: [{b}, {a}], none: None}}, "
     "{{held: {c}, more: [], none: None}})"),
    ("let w = [Two(a, b), One(c), Zero]\nConsole.log(w->Array.map(x => switch x {\n"
     "| Two(p, q) => (q, p)\n| One(p) as whole if whole == One(p) => (p, p)\n| _ => (a, a)\n}))",
     "[({b}, {a}), ({c}, {c}), ({a}, {a})]"),
    ("let m = SharedMap.make()\nm->SharedMap.set(a, b)\n"
     "let x = m->SharedMap.update(b, a, v => v)\nlet y = m->SharedMap.update(a, a, _ => c)\n"
     "Console.log((x, y, m->SharedMap.get(a), m->SharedMap.get(c), m->SharedMap.delete(b)))",
     "({a}, {c}, Some({c}), None, true)"),
    ("let swap = (mut xs: array<'a>) => {\nlet x = xs->Array.unsafeGet(0)\n"
     "xs[0] = xs->Array.unsafeGet(1)\nxs[1] = x\nxs\n}\nlet xs = [a, b]\n"
     "Console.log((swap(xs), xs, swap([b, c])))", "([{b}, {a}], [{a}, {b}], [{c}, {b}])"),
    ("let label = (~x: 'a, ~y: option<'a>=?, ~z: 'a=x) => (x, y, z)\nlet f = label(~y=b, ...)\n"
     "Console.log((label(~x=a), label(~x=a, ~z=c), f(~x=c)))",
     "(({a}, None, {a}), ({a}, None, {c}), ({c}, Some({b}), {c}))"),
    ("let ((none, same), empty, one, x) = ((None, x => x), [], [c], b)\n"
     "Console.log((none ?? a, none ?? \"s\", none ?? 7u8, same(x), same(1.5f32)))\n"
     "Console.log((empty->Array.concat([a]), empty->Array.concat([true]), one, none == Some(c)))",
     '({a}, "s", 7, {b}, 1.5)\n([{a}], [true], [{c}], false)'),
    ("let pair = (None, x => (x, [a]))\nlet (none, with) = pair\nlet _ = pair\n"
     "Console.log((with(b), with(\"t\"), none ?? c, none ?? (c, 2)))",
     '(({b}, [{a}]), ("t", [{a}]), {c}, ({c}, 2))'),
]
DECLARATIONS = ["type box<'a> = {mut held: 'a, mut more: array<'a>, none?: 'a}",
                "type few<'a> = Zero | One('a) | Two('a, 'a)"]


def program(seed, size):
    """The source of a program with `size` types, and what it prints."""
    random.seed(seed)
    zoo, functions, calls, expected = Zoo(), [], [], []
    for i in range(size):
        t, made, shown = zoo.any(random.choice([1, 2, 2, 3]))
        for k in random.sample(range(len(STEPS)), 12):
            code, printed = STEPS[k]
            name = f"step{i}x{k}"
            if random.random() < .5:
                functions.append(f"let {name} = (a: 'a, b: 'a, c: 'a): unit "
                                 f"where 'a: Ord, 'a: Eq, 'a: Hash, 'a: Show => {{\n{code}\n}}")
            else:
                functions.append(f"let {name} = (a: {t}, b: {t}, c: {t}): unit => {{\n"
                                 + code.replace("'a", t) + "\n}")
            calls.append(f"{name}({', '.join(made)})")
            expected.append(printed.format(a=shown[0], b=shown[1], c=shown[2]))
    return "\n".join([
        *zoo.declarations, *DECLARATIONS, *functions,
        "pub let main = (_args: array<string>): result<unit, Error.t> => {",
        *calls, "Ok()", "}", ""]), "\n".join(expected) + "\n"
