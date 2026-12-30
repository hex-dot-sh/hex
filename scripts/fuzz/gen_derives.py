"""Derives with attributes at random types, for scripts/fuzz/fuzz.py.

A derive reads what an attribute gives with the types of the field at hand,
and the attribute is written elsewhere: in another file, on a field of a type
that is not known yet, or on one that a type spread copies into other types
(reference, section 8). The two have to agree on what `'field` is, or a value
is read as another type.

The program has three files: `looks.hex` has a derive that shows each field
with what every attribute gives there, `types.hex` types that ask for it, and
`program.hex` some more, which copy fields of the first, and shows values of
them all. An attribute is a function written in place, the name of one, a
value, or what a call gives; it goes on fields, on optional ones or on both;
and its value has `'field` in its type or not. `money` is an `opaque` type with
its own `Show` and `Eq`, which the code of `types.hex` sees as an `int`.
"""
import random

from gen_generics import Zoo

# The parameter of a generic type; a closed type is ("is", text, made, shown).
OPEN = ("var",)
MONEY = ("is", "money", ["money(5)"] * 3, ["money"] * 3)


def option(t):
    return ("option", t)


def array(t):
    return ("array", t)


def text(t):
    if t == OPEN:
        return "'a"
    return t[1] if t[0] == "is" else f"{t[0]}<{text(t[1])}>"


def is_open(t):
    return t == OPEN or t[0] in ("option", "array") and is_open(t[1])


def at(t, arg):
    """`t` with `arg` in place of its parameter."""
    if t == OPEN:
        return arg
    return t if t[0] == "is" else (t[0], at(t[1], arg))


def value(t):
    """A value of the closed type `t`: as it is written, and as it is shown."""
    if t[0] == "is":
        i = random.randrange(3)
        return t[2][i], t[3][i]
    if random.random() < .3:
        return ("None", "None") if t[0] == "option" else ("[]", "[]")
    made, shown = value(t[1])
    return (f"Some({made})", f"Some({shown})") if t[0] == "option" else (f"[{made}]", f"[{shown}]")


class Attribute:
    """An attribute of a derive: `kind` says how it is written, `places` where
    it goes, and `whole` whether its value has `'field` in its type."""

    def __init__(self, name, kind, places):
        self.name, self.kind, self.places = name, kind, places
        self.whole = kind in ("same", "function", "text", "named", "empty", "none")

    def declared(self):
        code = {
            "same": "(n: 'field): 'field => n",
            "function": "(f: 'field => array<'field>): ('field => array<'field>) => f",
            "text": "(f: 'field => string): ('field => string) => f",
            "named": "twice",
            "empty": "[]",
            "none": "None",
            "plain": "around",
            "made": "adder(5)",
            "word": '"word"',
            "labels": "(n: int, ~by: 'field, ~or: option<'field>=?, ~times: int=3): string "
                      "where 'field: Show => `${n * times} ${[by]} ${[or]}`",
        }[self.kind]
        annotated = {"named": ": 'field => array<'field>", "empty": ": array<'field>",
                     "none": ": option<option<'field>>"}.get(self.kind, "")
        return f"  @attribute({', '.join(self.places)})\n  let {self.name}{annotated} = {code}"

    def seen(self, t, optional):
        """What `'field` is on a field of the type `t`."""
        if "OptionalField" in self.places and (optional or t[0] == "option"):
            return t if optional else t[1]
        return option(t) if optional else t

    def written(self, t, optional, inside):
        """The attribute on a field of the type `t`: its text, and what it is
        given, or None where it cannot go there. `inside` says that the code
        is in the file of `money`."""
        if "Field" not in self.places and not optional and t[0] != "option":
            return None
        seen = self.seen(t, optional)
        made = None if is_open(seen) else value(seen)
        if self.kind == "labels" and made is None:
            # Nothing says that `'a` has the `Show` it asks for.
            return None
        if self.kind in ("same", "named") and made is None:
            if seen[0] == "option":
                made = ("None", "None")
            elif seen[0] == "array":
                made = ("[]", "[]")
            else:
                return None
        n = random.randrange(100)
        if self.kind in ("same", "named"):
            return f"@{self.name}({made[0]})", made[1]
        if self.kind == "function":
            last = made[0] if made else "x"
            return f"@{self.name}(x => [x, {last}])", made[1] if made else None
        if self.kind == "text":
            if seen == MONEY:
                # With the operators of the type itself, or of an `int`.
                more = "x + 1" if inside else "x"
                return (f"@{self.name}(x => `${{x}} ${{x == {more}}}`)",
                        "5 false" if inside else "money true")
            return f"@{self.name}(_ => \"a text\")", "a text"
        if self.kind == "labels":
            more = random.random() < .5
            return (f"@{self.name}({n}, ~by={made[0]}{f', ~or={made[0]}' if more else ''})",
                    (n, made[1], more))
        if self.kind in ("plain", "made"):
            return f"@{self.name}({n})", n
        return f"@{self.name}", None

    def read(self, inside):
        """The code that shows what it gives on the field `f`, in the function
        for the optional ones if `inside`."""
        got = f"f.attrs.{self.name}"
        if self.kind not in ("function", "text"):
            return f"${{[{got}]}}"
        if inside and "OptionalField" in self.places:
            return f"${{[{got}->Option.map(g => f.value->Option.map(g))]}}"
        return f"${{[{got}->Option.map(g => g(f.value))]}}"

    def shows(self, given, shown, inside):
        """What that prints where it is written with `given`, for a value that
        is shown as `shown`: None for `None`."""
        if self.kind in ("function", "text"):
            held = shown
            if inside and "OptionalField" in self.places:
                if shown == "None":
                    return "[Some(None)]"
                held = shown.removeprefix("Some(").removesuffix(")")
            gives = f'"{given}"' if self.kind == "text" else f"[{held}, {given or held}]"
            if inside and "OptionalField" in self.places:
                gives = f"Some({gives})"
        elif self.kind == "labels":
            n, by, more = given
            by = by.replace("\\", "\\\\").replace('"', '\\"')
            gives = f'"{n * 3} [{by}] [{f"Some({by})" if more else "None"}]"'
        else:
            gives = {
                "same": given, "named": f"[{given}, {given}]", "empty": "[]", "none": "None",
                "plain": f'{{low: "{given}", high: 1}}', "made": f"{given}",
                "word": '"word"'}[self.kind]
            if self.kind == "made":
                gives = str(given + 5)
        return f"[Some({gives})]"


class Field:
    def __init__(self, name, t, optional, attributes):
        self.name, self.t, self.optional, self.attributes = name, t, optional, attributes

    def written(self):
        marks = "".join(f"{mark} " for mark, _ in self.attributes.values())
        return f"{marks}{self.name}{'?' if self.optional else ''}: {text(self.t)}"

    def at(self, arg):
        return Field(self.name, at(self.t, arg), self.optional, self.attributes)

    def value(self):
        """How a value of it is written in a record, and how a derive shows it."""
        if not self.optional:
            made, shown = value(self.t)
            return f"{self.name}: {made}", shown
        if random.random() < .4:
            return None, "None"
        made, shown = value(self.t)
        return f"{self.name}: {made}", f"Some({shown})"


class Program:
    def __init__(self, seed, size):
        random.seed(seed)
        self.zoo, self.files, self.types = Zoo(), {"types": [], "program": []}, []
        self.optional = random.random() < .7
        kinds = ["same", "function", "text", "named", "empty", "none", "plain", "made", "word",
                 "labels"]
        places = [["Field"], ["Field", "OptionalField"], ["OptionalField"]]
        self.attributes = [
            Attribute(f"on{i}", kind, random.choice(places if self.optional else places[:2]))
            for i, kind in enumerate(random.sample(kinds, 5))]
        for i in range(size):
            home = "types" if i < size - 2 else "program"
            (self.record if random.random() < .7 else self.variant)(i, home)

    def closed(self):
        t = ("is", *self.zoo.any(1)) if random.random() < .8 else MONEY
        while t[3][0].startswith(("None", "Some(")):
            # An option, also by another name: those are made here.
            t = ("is", *self.zoo.any(1))
        for _ in range(random.choice([0, 0, 1, 1, 2])):
            t = option(t) if random.random() < .8 else array(t)
        return t

    def some(self, generic):
        """A type for a field."""
        if not generic or random.random() < .3:
            return self.closed()
        return random.choice([OPEN, OPEN, option(OPEN), array(OPEN), option(option(OPEN))])

    def fields(self, name, generic, home):
        """The fields of a record, and how they are written."""
        fields, lines = [], []
        records = [(base, takes, inner[0][1]) for base, takes, inner in self.types
                   if inner[0][0] is None]
        if records and random.random() < .6:
            base, takes, inner = random.choice(records)
            arg = random.choice([OPEN, option(OPEN), self.closed()]) if generic else self.closed()
            lines.append(f"...{base}{f'<{text(arg)}>' if takes else ''}")
            fields += [field.at(arg) for field in inner]
        for k in range(random.randrange(1, 4)):
            t, optional, attributes = self.some(generic), random.random() < .25, {}
            for attribute in self.attributes:
                if random.random() < .6:
                    mark = attribute.written(t, optional, home == "types")
                    if mark:
                        attributes[attribute.name] = mark
            field = Field(f"{name}x{k}", t, optional, attributes)
            fields.append(field)
            lines.append(field.written())
        return fields, "{\n  " + ",\n  ".join(lines) + ",\n}"

    def declare(self, i, generic, body, inner, home):
        name = f"shape{i}"
        head = f"{name}<'a>" if generic else name
        pub = "pub " if home == "types" else ""
        self.files[home].append(f"@deriving(Look)\n@whole(_ => {i})\n{pub}type {head} = {body}")
        self.types.append((name, generic, inner))

    def record(self, i, home):
        generic = random.random() < .6
        fields, body = self.fields(f"f{i}", generic, home)
        self.declare(i, generic, body, [(None, fields)], home)

    def variant(self, i, home):
        """A variant: one constructor with a record, one with values by
        position, whose fields have no attributes, and one with none."""
        generic = random.random() < .6
        fields, body = self.fields(f"f{i}", generic, home)
        values = [Field(str(k), self.some(generic), False, {}) for k in range(2)]
        marks = [f"@part({i}) " if random.random() < .5 else "" for _ in range(3)]
        listed = ", ".join(text(field.t) for field in values)
        self.declare(
            i, generic,
            f"\n  | {marks[0]}C{i}a({body})\n  | {marks[1]}C{i}b({listed})\n  | {marks[2]}C{i}c",
            [(("C%da" % i, marks[0]), fields), (("C%db" % i, marks[1]), values),
             (("C%dc" % i, marks[2]), [])], home)

    def looks(self):
        reads = {}
        for inside in (False, True):
            parts = [a.read(inside) for a in self.attributes if inside or self.readable(a)]
            reads[inside] = "`${f.name} ${f.optional} ${[f.value]} " + " ".join(parts or ["."]) + "`"

        def folds(line):
            if not steady:
                return f"(all, f) => all->Array.concat([{line}])"
            last = random.choice(["all", "return all"])
            return f"(mut all, f) => {{\n      all->Array.push({line})\n      {last}\n    }}"

        def walk(value, head):
            """The function that shows `value`, after the line `head`."""
            nonlocal steady
            if random.random() < .5:
                more = f",\n      ~optional=f => {reads[True]}" if self.optional else ""
                return (f"[`{head}`]->Array.concat(Fields.map({value},\n      f => {reads[False]}"
                        f"{more}))")
            # A fold that changes what it was given leaves the start as it is.
            steady = random.random() < .6
            more = f",\n      ~optional={folds(reads[True])}" if self.optional else ""
            start = random.choice(["start", "[]"])
            return (f"{{\n    let start = [`{head}`]\n"
                    f"    let all = Fields.fold({value}, {start},\n      {folds(reads[False])}{more})\n"
                    f"    start->Array.concat(all{'->Array.slice(1, 99)' if start == 'start' else ''})\n  }}")
        steady = False
        shared = [a.declared() for a in self.attributes] + [
            "  @attribute(Type)\n  let whole = (f: 'field => int): ('field => int) => f"]
        whole = "${[self.attrs.whole->Option.map(g => g(value))]}"
        return "\n".join([
            "pub type range = {low: string, high: int}",
            "let around = (n: int): range => {low: `${n}`, high: 1}",
            "let twice = x => [x, x]",
            "let adder = (n: int) => (m: int) => n + m",
            "pub trait Look = { let look: self => array<string> }",
            "pub derive Look for record where 'field: Show = {", *shared,
            f"  let look = value => {walk('value', whole)}",
            "}",
            "pub derive Look for variant where 'field: Show = {", *shared,
            "  @attribute(Constructor)\n  let part = around",
            "  let look = value => Constructors.match(value, c => "
            f"{walk('c', whole + ' ${c.name} ${[c.attrs.part]}')})",
            "}", ""])

    def readable(self, attribute):
        """Whether the function that is not for the optional fields may read
        it."""
        if self.optional:
            return "Field" in attribute.places
        return attribute.places == ["Field"] or not attribute.whole

    def line(self, field, shown):
        """What the derive shows of `field`, of a closed type."""
        is_option = field.optional or field.t[0] == "option"
        inside = self.optional and is_option
        parts = [field.name, "true" if is_option else "false", f"[{shown}]"]
        for a in self.attributes:
            if not inside and not self.readable(a):
                continue
            mark = field.attributes.get(a.name)
            parts.append(a.shows(mark[1], shown, inside) if mark else "[None]")
        return " ".join(parts if len(parts) > 3 else [*parts, "."])

    def shown(self, name, generic, constructor, fields):
        """The code that shows a value, and what it prints."""
        arg = self.closed()
        made, lines = [], []
        for field in fields:
            here = field.at(arg)
            code, shown = here.value()
            made += [code] if code else []
            lines.append(self.line(here, shown))
        head = f"[Some({name.removeprefix('shape')})]"
        code = f"{{{', '.join(made)}}}"
        if constructor:
            (called, mark) = constructor
            part = f'Some({{low: "{name.removeprefix("shape")}", high: 1}})' if mark else "None"
            head += f" {called} [{part}]"
            if called.endswith("b"):
                code = ", ".join(value.split(": ", 1)[1] for value in made)
            code = called if called.endswith("c") else f"{called}({code})"
        n = self.shows = getattr(self, "shows", 0) + 1
        return (f"let v{n}: {name}{f'<{text(arg)}>' if generic else ''} = {code}\n"
                f"Look.look(v{n})->Array.forEach(line => Console.log(line))", [head, *lines])

    def main(self):
        calls, expected = [], []
        for name, generic, inner in self.types:
            for _ in range(2 if generic else 1):
                for constructor, fields in inner:
                    code, lines = self.shown(name, generic, constructor, fields)
                    calls.append(code)
                    expected += lines
        main = "\n".join(["open Looks", "open Types", *self.files["program"],
                          "pub let main = (_: array<string>): result<unit, Error.t> => {",
                          *calls, "Ok()", "}", ""])
        return main, "\n".join(expected) + "\n"


def check(seed, trial):
    program = Program(seed, 5)
    main, expected = program.main()
    (trial.folder / "looks.hex").write_text(program.looks())
    (trial.folder / "types.hex").write_text("\n".join([
        "open Looks", "pub opaque type money = int",
        'impl Show for money = { let show = _ => "money" }',
        "impl Eq for money = { let equal = (_, _) => true }",
        "pub let money = (n: int): money => n",
        *(f"pub {d}" for d in program.zoo.declarations), *program.files["types"], ""]))
    return trial.prints(main, expected)
