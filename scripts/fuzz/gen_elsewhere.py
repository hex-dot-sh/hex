"""Programs in which one place asks and another place answers.

`There.hex` has `opaque` types with operators of their own, cells that nobody
gives a type, and functions that add, compare, show and keep values of types
they do not know. `program.hex` calls them, and so finds what the types are;
or a `try` finds it, or an alias that stands for a bare `'a`. Type variables
are named deep inside a function and used again outside that place, also in
the attributes of a derive that a type spread copies. Values of two types are
the keys of maps and sets that are put in one array: each must still find its
own key.

As in `gen_loose.py`, what the type checker refuses is taken out until it
accepts the rest, and then both builds must agree, and nothing may crash or
leak.
"""
import random
import re

from gen_loose import OWN_FAULT, Program

NUM = """impl Num for %s = {
  let add = (x, y) => %s
  let subtract = (x, _) => x
  let multiply = (_, y) => y
  let divide = (x, _) => x
  let remainder = (_, y) => y
  let negate = x => x
}
"""
OWN = """impl Eq for %s = { let equal = (_, _) => true }
impl Ord for %s = { let compare = (_, _) => 0 }
impl Hash for %s = { let hash = _ => 7 }
"""
THERE = (
    "pub trait Conv<'k> = { let conv: self => 'k }\n"
    "pub opaque type tag = string\n" + NUM % ("tag", "`<${x}+${y}>`") + OWN % (("tag",) * 3)
    + "impl Show for tag = { let show = x => `t:${x}` }\n"
    "pub opaque type hook = int => int\n" + OWN % (("hook",) * 3)
    + "pub opaque type cents = int\n" + NUM % ("cents", "x + y + 1000")
    + "pub opaque type plain = string\n"
    "pub opaque type wrap<'a> = 'a\n"
    "pub opaque type twin<'a> = wrap<'a>\n"
    "pub opaque type list<'a> = array<'a>\n"
    # Hashes that see what an alias hides: its `Show`, its own `impl`, and
    # which of two types it is.
    "pub opaque type own<'a> = 'a\n"
    "impl Eq for own<'a> where 'a: Eq = { let equal = (a, b) => [a] == [b] }\n"
    "impl Hash for own<'a> where 'a: Show = { let hash = x => { let y: 'a = x\nhash(`own${[y]}`) } }\n"
    "pub type pair<'a> = {v: 'a}\n"
    "impl Eq for pair<string> = { let equal = (_, _) => true }\n"
    "impl Hash for pair<string> = { let hash = _ => 5 }\n"
    "pub type said<'a> = {it: 'a}\n"
    "impl Hash for said<'a> where 'a: Show = { let hash = x => hash(`${[x.it]}`) }\n"
    "@noShow pub opaque type mute = string\n"
    "@noEq pub opaque type never = string\n"
    "@noShow pub opaque type dark<'a> = 'a\n"
    "impl Conv<int> for string = { let conv = s => s->String.length }\n"
    "impl Conv<string> for int = { let conv = n => `${n}` }\n"
    "impl Conv<'a> for option<'a> = { let conv = o => o ?? panic(\"none\") }\n"
    "impl Conv<'a> for array<'a> = { let conv = o => o->Array.at(0) ?? panic(\"empty\") }\n"
    "impl From<string> for tag = { let from = s => s }\n"
    "impl From<int> for cents = { let from = n => n }\n"
    "pub let tag = (n: int): tag => `t${n}`\n"
    "pub let hook = (n: int): hook => x => x + n\n"
    "pub let cents = (n: int): cents => n\n"
    "pub let plain = (n: int): plain => `p${n}`\n"
    "pub let mute = (n: int): mute => `m${n}`\n"
    "pub let never = (n: int): never => `n${n}`\n"
    "pub let own = (x: 'a): own<'a> => x\n"
    "pub let pair = (x: 'a): pair<'a> => {v: x}\n"
    "pub let said = (x: 'a): said<'a> => {it: x}\n"
    "pub let wrap = (x: 'a): wrap<'a> => x\n"
    "pub let twin = (x: 'a): twin<'a> => x\n"
    "pub let dark = (x: 'a): dark<'a> => x\n"
    "pub let list = (x: 'a): list<'a> => [x]\n"
    "pub let bare = (x: wrap<'a>): 'a => x\n"
    "pub let light = (x: dark<'a>): 'a => x"
)
# The types with a value that a function here can name, as `There.hex` does.
NAMED = {"tag": "tag(1)", "hook": "hook(1)", "cents": "cents(1)", "plain": "plain(1)",
         "mute": "mute(1)", "never": "never(1)", "string": '"s"', "int": "2"}


class Maker:
    def __init__(self, rng):
        self.rng = rng
        self.count = 0
        self.cells = []

    def one(self, *choices):
        return self.rng.choice(choices)

    def often(self, share):
        return self.rng.random() < share

    def fresh(self, prefix="k"):
        self.count += 1
        return f"{prefix}{self.count}"

    # Type variables that are named where they do not belong.

    def deep(self, var):
        """An `int` whose code names `var`, some levels deep."""
        return self.one(f"([(y: {var}) => y]->Array.length)", f"([(y: {var}, _) => [y]]->Array.length)",
                        f"{{ let _ = {{ let q: option<{var}> = None\n1 }}\n1 }}",
                        f"(switch (_: {var}) => 1 {{ | _ => 1 }})")

    def held(self, z, x):
        """`z` put into a value of its own and taken out, or else `x`."""
        h, s = self.fresh("h"), self.fresh("s")
        put, take = self.one(
            (f"Some({z})", f"switch {h} {{ | Some({s}) => {s} | None => {x} }}"),
            (f"[{z}]", f"switch {h} {{ | [{s}, ..._] => {s} | _ => {x} }}"),
            (f"() => {z}", f"if {self.one('true', 'false')} {{ {h}() }} else {{ {x} }}"),
            (f"({z}, 1)", f"switch {h} {{ | ({s}, 1) => {s} | _ => {x} }}"),
            (f"Ok({z})", f"switch {h} {{ | Ok({s}) => {s} | Error({s}) => {s} }}"),
        )
        return f"{{ let {h} = {put}\n{take} }}"

    def two(self, var):
        """A function of a `var` and another value that gives one of them."""
        z, x = self.fresh("z"), self.fresh("x")
        return f"({z}: {var}, {x}) => {self.held(z, x)}"

    def named(self, a, b):
        """Lines that name a type variable deep in a `let` and again in it."""
        f, var, z = self.fresh("f"), f"'n{self.count}", self.fresh("z")
        body = self.one(
            f"let {f} = (_: int) => {{ let _ = {self.deep(var)}\n{self.two(var)} }}",
            f"let {f} = (n: int) => {{ let Some(_) = if {self.deep(var)} == n {{ Some(1) }} else {{ None }} "
            f"else {{ return {self.two(var)} }}\n({z}, _) => {z} }}",
            f"let {f} = (_: int) => {{ let mut n = {self.deep(var)}\nwhile n > 9 {{ n = n - 1 }}\n"
            f"{self.two(var)} }}",
            f"let rec {f} = (n: int) => if n > 5 {{ {self.deep(var)}\n{self.two(var)} }} "
            f"else {{ {f}(n + 3) }}",
        )
        return [body, f"let {self.fresh()} = {f}({self.one(1, 2)})({a}, {b})"], f"k{self.count}"

    # `There.hex`.

    def line(self, names):
        """One line of a function, and the names it gives."""
        a, b, k = self.one(*names), self.one(*names), self.fresh()
        kind = self.one("asks", "asks", "asks", "keeps", "keeps", "reads", "alike", "wraps", "wraps",
                        "says", "local", "named", "tried", "value", "keyed", "keyed")
        if kind == "asks":
            asked = self.one(f"{a} + {b}", f"{a} + {a}", f"-{a}", f"{a} == {b}", f"{a} < {b}",
                             f"compare({a}, {b})", f"hash({a}) == hash({b})", f"`${{{a}}} ${{[{b}]}}`",
                             f"[{a}] == [{b}]")
            return [f"let {k} = {asked}"], [k]
        if kind in ("keeps", "reads") and not self.cells:
            kind = "alike"
        if kind == "keeps":
            cell, holds = self.one(*self.cells)
            put = {"[]": f"[{a}]", "None": f"Some({a})", "Map.make()": f"Map.fromEntries([(1, {a})])",
                   "x => x": f"_ => {a}"}[holds]
            return [f"let _ = {cell}->Shared.update(_ => {put})"], []
        if kind == "reads":
            cell, holds = self.one(*self.cells)
            read = {"[]": f"Shared.get({cell})->Array.at(0) ?? {a}", "None": f"Shared.get({cell}) ?? {a}",
                    "Map.make()": f"Shared.get({cell})->Map.get(1) ?? {a}",
                    "x => x": f"Shared.get({cell})({a})"}[holds]
            return [f"let {k} = {read}"], [k]
        if kind == "alike":
            other = self.one(b, f"wrap({b})", f"twin({b})", f"bare({b})", f"light({b})",
                             f"Conv.conv({b})")
            return [f"let {k} = [{a}, {other}]"], [k]
        if kind == "wraps":
            made = self.one(f"wrap({a})", f"twin({a})", f"bare({a})", f"dark({a})", f"light({a})",
                            f"list({a})", f"Conv.conv({a})", f"Some({a})")
            return [f"let {k} = {made}"], [k]
        if kind == "keyed":
            return [self.keyed(a, b, k)], [k]
        if kind == "says":
            type_ = self.one(*NAMED)
            return [f"let {k}: {type_} = {a}"], [k]
        if kind == "local":
            f, x, var = self.fresh("f"), self.fresh("x"), f"'v{self.count}"
            head = self.one(x, f"{x}: {var}", f"{x}: wrap<{var}>", f"{x}: twin<{var}>")
            asks, body = self.one(("Num", f"{x} + {x}"), ("Eq", f"{x} == {x}"), ("Ord", f"{x} < {x}"),
                                  ("Show", f"`${{{x}}}`"), ("Num", f"-{x}"))
            where = f" where {var}: {asks}" if var in head else ""
            return [f"let {f} = ({head}){where} => {body}", f"let {k} = {f}({a})"], [k]
        if kind == "named":
            lines, name = self.named(a, b)
            return lines, [name]
        if kind == "tried":
            type_, r, e = self.one(*NAMED), self.fresh("r"), self.fresh("e")
            return [f"let {k} = switch ((): result<int, {type_}> => {{ "
                    f"let {r} = if {self.one('true', 'false')} {{ Error({a}) }} else {{ Ok(1) }}\n"
                    f"let n = try {r}\nOk(n) }})() {{ | Ok(_) => None | Error({e}) => Some({e}) }}"], [k]
        # A hash is another number in each process.
        op, given = self.one(("compare", f"{a}, {b}"), ("hash", f"{a}) == hash({b}"))
        return [f"let {op}{k} = {op}", f"let {k} = {op}{k}({given})"], [k]

    def keyed(self, a, b, k):
        """Two maps or sets in one array, each asked for the key it holds."""
        around = self.one("%s", "said(%s)", "said(%s)", "pair(%s)", "[%s]", "Some(%s)")
        # Of one type here, or of two that differ only in an alias.
        if self.often(0.3):
            type_ = self.one("mute", "plain", "tag", "never")
            x, y = '"s"', f"{{ let y: {type_} = \"s\"\ny }}"
        else:
            x, y = self.one(("%s", "own(%s)"), ("%s", "own(%s)"), ("%s", "wrap(%s)"), ("%s", "%s"),
                            ("wrap(%s)", "twin(%s)"), ("own(%s)", "wrap(%s)"))
            x, y = x % a, y % (a if self.often(0.7) else b)
        x, y = around % x, around % y
        if self.often(0.5):
            x, y = y, x
        one, has = self.one(
            ("Set.fromArray([%s])", "Set.has(m, %s)"),
            ("Map.fromEntries([(%s, 1)])", "Map.has(m, %s)"),
            ("{ let mut s = Set.make()\ns->Set.add(%s)\ns }", "Set.has(m, %s)"),
        )
        found = "true" if self.often(0.5) else f"{{ let e = {k}m == {k}m\ne }}"
        return (f"let {k}m = [{one % x}, {one % y}]\n"
                f"let {k} = if {k}m->Array.every(m => {has % x} || {has % y}) {{ {found} }} "
                f"else {{ panic(\"wrong: a key was lost\") }}")

    def function(self, there, name, inside):
        names = [self.fresh("p") for _ in range(self.one(1, 1, 2, 2, 3))]
        # What a call has to wrap an argument in, and what the head says of it.
        wraps = [self.one("", "", "", "", "wrap", "twin") for _ in names]
        head = [f"{p}: {w}<'a{name}>" if w else self.one(p, p, p, f"{p}: 'a{name}")
                for p, w in zip(names, wraps)]
        asks = [f"'a{name}: {t}" for t in ("Num", "Eq", "Ord", "Hash", "Show") if self.often(0.7)]
        where = f" where {', '.join(asks)}" if asks and any(":" in p for p in head) else ""
        lines = []
        for _ in range(self.rng.randint(2, 6)):
            made, more = self.line(names)
            lines.append([inside + "  " + line for line in made])
            names += more
        # A line with two texts goes whole: the first is of no use alone.
        lines = [["\n".join(made)] for made in lines]
        last = ", ".join(self.rng.sample(names, min(len(names), 3)))
        there.item([f"{inside}pub let {name} = ({', '.join(head)}){where} => {{", *lines,
                    f"{inside}  ({last})" if "," in last else f"{inside}  {last}", inside + "}"])
        return wraps

    def given(self, prefix, wraps):
        """The arguments of a call. Most functions want one type for all."""
        value, same = self.value(prefix), self.often(0.75)
        values = [value if same else self.value(prefix) for _ in wraps]
        return ", ".join(f"{prefix}{w}({v})" if w and self.often(0.9) else v
                         for w, v in zip(wraps, values))

    def value(self, prefix, depth=1):
        """An argument for a function that takes any type."""
        plain = [f"{prefix}{NAMED[t]}" for t in (
            "tag", "tag", "cents", "cents", "hook", "plain", "mute", "never")]
        choices = plain * 2 + ["3", '"a"', "1.5"]
        if depth > 0:
            inner = self.value(prefix, depth - 1)
            choices += [f"{prefix}{w}({inner})" for w in (
                "wrap", "wrap", "twin", "twin", "dark", "list", "own")]
            choices += [f"Some({inner})", f"[{inner}]"]
        return self.rng.choice(choices)

    # A derive whose attribute is copied by a spread.

    def derive(self, here):
        sides = {"'field": "f.value", "string": '"abc"', "int": "5"}
        for shape, each in (("record", "Fields.map(v, f => %s)"),
                            ("variant", "Constructors.match(v, c => Fields.map(c, f => %s))")):
            takes, gives = self.one(*sides), self.one(*sides)
            kind = f"('field, {takes}) => {gives}"
            use = f"switch f.attrs.tag {{ | Some(g) => `${{g(f.value, {sides[takes]})}}` | None => \"-\" }}"
            if shape == "record" and self.often(0.4):
                use = '"-"'
            here.item([f"derive Look for {shape} where 'field: Show = {{",
                       f"  @attribute(Field) let tag = (f: {kind}): ({kind}) => f",
                       f"  let look = v => {each % use}->Array.join(\",\")", "}"])
        var = self.one("'a", "'a", "'b")
        v, o, i = self.fresh("v"), self.fresh("o"), self.fresh("i")
        inner = (f"({v}, {o}) => {{ let {i} = {self.two(var)}\n"
                 f"{i}({self.one(f'{v}, {o}', f'{o}, {v}')}) }}")
        arg = self.one(inner, self.two(var), f"{{ let _ = {self.deep(var)}\n{inner} }}",
                       f"{{ let _ = {{ let _ = {self.deep(var)}\n1 }}\n{inner} }}")
        item = self.one("'a", "'a", "'a", "int", "string")
        here.item(["@deriving(Look)", f"type page<'a> = {{ @tag({arg}) item: {item}, z: 'a }}"])
        calls = []
        for to, value in (("int", "4096"), ("string", '"text"')):
            held = {"'a": value, "int": "7", "string": '"it"'}[item]
            name = f"copy{to}"
            text, make = self.one(
                (f"{{...page<{to}>, more: int}}", f"{{item: {held}, z: {value}, more: 1}}"),
                (f"In{to}({{...page<{to}>}})", f"In{to}({{item: {held}, z: {value}}})"),
                (f"In{to}({{...page<{to}>}}) | No{to}", f"In{to}({{item: {held}, z: {value}}})"),
            )
            here.item(["@deriving(Look)", f"type {name} = {text}"])
            here.item([f"let make{to} = (): {name} => {make}"])
            calls.append(f"Look.look(make{to}())")
        var = f"'n{self.count}"
        here.item(["type one = {one: int}", "trait Deep = { let deep: self => string }",
                   "derive Deep for record = {", "  let deep = v => {",
                   f"    let run = (_: int) => {{ let _ = Fields.map(v, _ => {self.deep(var)})\n"
                   f"{self.two(var)} }}",
                   f"    `${{run(1)({self.one('4096', '8', chr(34) + 's' + chr(34))}, "
                   f"{self.one('4096', chr(34) + 'abc' + chr(34))})}}`", "  }", "}",
                   "@deriving(Deep) type deep = {one: int}",
                   "let one: deep = {one: 1}"])
        return [*calls, "Deep.deep(one)"]

    def programs(self):
        rng, there, here = self.rng, Program(), Program()
        there.fixed(THERE)
        for i in range(rng.randint(1, 3)):
            holds = self.one("[]", "[]", "None", "Map.make()", "x => x")
            there.item([f"pub let c{i} = Shared.make({holds})"])
            self.cells.append((f"c{i}", holds))
        functions = []
        for i in range(rng.randint(2, 5)):
            functions.append((f"f{i}n", self.function(there, f"f{i}n", "")))
        if self.often(0.4):
            there.fixed("pub module In = {")
            functions.append(("In.gn", self.function(there, "gn", "  ")))
            there.fixed("}")
        if self.often(0.4):
            name, wraps = self.one(*functions)
            there.item([f"pub let used = () => {name}({self.given('', wraps)})"])
            functions.append(("used", []))
        here.fixed("trait Look = { let look: self => string }")
        opened = self.often(0.2)
        if opened:
            here.fixed("open There")
        calls = self.derive(here) if self.often(0.4) else []
        for name, wraps in functions * 3:
            prefix = "" if opened and self.often(0.5) else "There."
            calls.append(f"{prefix}{name}({self.given('There.', wraps)})")
        rng.shuffle(calls)
        # A cell that `There` left open gets its type here.
        for cell, holds in self.cells:
            if self.often(0.3):
                value = self.value("There.")
                put = {"[]": f"[{value}]", "None": f"Some({value})", "x => x": f"_ => {value}",
                       "Map.make()": f"Map.fromEntries([(1, {value})])"}[holds]
                calls.insert(0, f"There.{cell}->Shared.update(_ => {put})")
            calls.append(f"Shared.get(There.{cell})")
        here.fixed("pub let main = (_: array<string>): result<unit, Error.t> => {")
        here.item([[f"  Console.log({call})"] for call in calls])
        here.fixed("  Ok()\n}")
        return there, here


def check(seed, trial):
    name = "program"
    there, here = Maker(random.Random(seed)).programs()
    for _ in range(60):
        (trial.folder / "There.hex").write_text(there.text())
        code, said = trial.build(here.text(), name)
        if code == 0:
            return trial.both_ways(name)
        if code != 1 or any(fault in said for fault in OWN_FAULT):
            return [f"hex build: {trial.build_problem(code, said)}"]
        # What is wrong in `There.hex` is often why a call of it is refused.
        for file, program in (("There", there), (name, here)):
            at = {int(line) for line in re.findall(rf"--> (?:\./)?{file}\.hex:(\d+):", said)}
            if program.drop(at):
                break
        else:
            return [f"refused where nothing can be taken out:\n{said.strip()[:2000]}"]
    return []
