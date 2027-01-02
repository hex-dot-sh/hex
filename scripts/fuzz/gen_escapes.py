"""Closures that are kept and change a `let mut`, for scripts/fuzz/fuzz.py.

A closure that may run later, or on another task, may not change a variable
from outside it (reference, section 5): two tasks could then change the same
data. Each attempt below sends such a closure along a random way through
functions, patterns, records, containers and traits to eight tasks, and `hex`
has to refuse every one of them.

Then the refused attempts are lowered all the same, and the second look at
such closures, which reads the code that lowering makes
(crates/hex-codegen/src/spot.rs), has to find every one of them too.

An attempt that has another error too, such as a type that the way does not
fit, says nothing: it is left out, and the others are built again.
"""
import random
import re

DECLARATIONS = """type cb = () => unit
type box = {f: () => unit}
type gbox<'a> = {v: 'a}
type obox = {o?: () => unit}
type mbox = {mut m: () => unit}
type wrap = | W(() => unit) | Z
type lwrap = | L({f: () => unit})
let nop = () => ()
let id = x => x
let typedId = (x: 'a): 'a => x
let asId = (x as y) => y
let labeled = (~f: () => unit) => f
let optional = (~f: option<() => unit>=None, ~d: () => unit) => f ?? d
let marked = (~f: option<() => unit>=?, ~d: () => unit) => f ?? d
let viaCallback = (f, k) => k(f)
let first = ((a, _b)) => a
let unbox = ({f}: box) => f
let unwrap = (w, d) => switch w { | W(f) => f | Z => d }
let eta = f => () => f()
let rec loop = (n: int, f: cb): cb => if n <= 0 { f } else { loop(n - 1, f) }
let rec even = (n: int, f: cb): cb => if n <= 0 { f } else { odd(n - 1, f) }
and odd = (n: int, g: cb): cb => if n <= 0 { g } else { even(n - 1, g) }
let second = (_n: int, f: cb) => f
let assigned = (f: cb) => { let mut kept = nop
kept = f
kept }
module M = {
let id = x => x
module N = { let keep = (~f, _n: int) => f }
}
trait Hold = { let hold: (self, () => unit) => (() => unit) }
impl Hold for int = { let hold = (_n, f) => f }
trait Thru<'a> = { let thru: (self, 'a) => 'a }
impl Thru<() => unit> for string = { let thru = (_s, f) => f }"""

# What gives back the closure `$e`; `$n` is a number of its own.
WAYS = [
    "$e", "($e)", "id($e)", "typedId($e)", "asId($e)", "$e->id", "$e->M.id", "eta($e)",
    "labeled(~f=$e)", "optional(~f=Some($e), ~d=nop)", "optional(~d=$e)",
    "marked(~f=$e, ~d=nop)", "marked(~d=$e)",
    "viaCallback($e, z$n => z$n)", "viaCallback($e, id)",
    "first(($e, 1))", "unbox({f: $e})", "unwrap(W($e), nop)", "unwrap(Z, $e)",
    "loop(2, $e)", "even(3, $e)", "second(1, $e)", "second(1, ...)($e)", "second(_, $e)(1)",
    "assigned($e)", "M.N.keep(~f=$e, 1)", "1->Hold.hold($e)", 'Thru.thru("a", $e)',
    "{ let z$n = $e\nz$n }", "{ let mut z$n = nop\nz$n = $e\nz$n }",
    "{ let (z$n, _) = ($e, 2)\nz$n }", "{ let z$n as y$n = $e\ny$n }",
    "{ let k$n = q$n => q$n\nk$n($e) }", "{ let k$n = ((_ as q$n)) => () => q$n()\nk$n($e) }",
    "{ let W(z$n) = W($e) else { return nop }\nz$n }",
    "{ let mut o$n = nop\nfor _ in 1 to 1 { o$n = $e }\no$n }",
    "{ let mut o$n = [nop]\no$n->Array.push($e)\no$n->Array.at(-1) ?? nop }",
    "{ let mut o$n = [nop]\no$n[0] = $e\no$n[0] ?? nop }",
    "{ let mut o$n = nop\n[1]->Array.forEach(_ => { o$n = $e })\no$n }",
    "{ let mut o$n: mbox = {m: nop}\no$n.m = $e\no$n.m }",
    "{ let mut o$n = Map.make()\no$n->Map.set(1, $e)\no$n->Map.get(1) ?? nop }",
    "{ let s$n = Shared.make(nop)\nlet _ = s$n->Shared.update(_ => $e)\ns$n->Shared.get }",
    "{ let (s$n, r$n) = Channel.bounded(1)\ns$n->Channel.send($e)\nr$n->Channel.receive ?? nop }",
    "{ if 1 > 0 { return $e }\nnop }",
    "{ let r$n: result<cb, string> = Ok($e)\ntry r$n catch {\n| _ => nop\n} }",
    "(if 1 > 0 { $e } else { nop })", "(switch 1 {\n| 1 => $e\n| _ => nop\n})",
    "(switch $e {\n| z$n => z$n\n})",
    "(switch ($e, 1) {\n| (z$n, 1) => z$n\n| (z$n as y$n, _) => y$n\n})",
    "(switch Some($e) {\n| Some(z$n) => z$n\n| None => nop\n})",
    "(switch Ok($e) {\n| Ok(z$n) => z$n\n| Error(()) => nop\n})",
    "(switch L({f: $e}) {\n| L({f: z$n}) => z$n\n})",
    "(switch [$e, nop] {\n| [z$n, ..._] => z$n\n| _ => nop\n})",
    "([$e][0] ?? nop)", "(None ?? $e)", "(Some($e) ?? nop)", "({v: $e}).v",
    "{ let b$n: obox = {o: $e}\nb$n.o ?? nop }",
    "(x$n => x$n)($e)", "(() => $e)()", "(() => ($e)())",
    "Option.getOr(Some($e), nop)", "Option.getOr(None, $e)",
    "([1]->Array.map(_ => $e)->Array.at(0) ?? nop)", "[1]->Array.reduce($e, (z$n, _) => z$n)",
    "(Iter.fromArray([1])->Iter.map(_ => $e)->Iter.toArray->Array.at(0) ?? nop)",
    "Shared.make($e)->Shared.get", "(Some(1)->Option.map(_ => $e) ?? nop)",
    "(Task.both(() => $e, () => 1)->first)", "(Task.isolate(() => $e)->Result.getOr(nop))",
]
# Ways for a function to take the closure as `g`, each with how it is called.
PARAMETERS = [
    ("g", "$e"), ("g: () => unit", "$e"), ("g: cb", "$e"), ("(q as g)", "$e"),
    ("(g as q)", "$e"), ("(_ as g)", "$e"), ("g as q: cb", "$e"), ("g as q", "$e"),
    ("(g as q) as p: cb", "$e"), ("(g | g)", "$e"), ("~g", "~g=$e"), ("~g: cb", "~g=$e"),
    ("_a, g", "1, $e"), ("~d=1, g", "$e"), ("g, ~d: int=2", "$e, ~d=3"), ("mut g", "$e"),
    ("mut g: cb", "$e"), ("~g: cb=nop", "~g=$e"),
]
CHANGE = "() => { xs->Array.push(\"x\") }"
CLOSURE = re.compile(r"closure")
ERROR = re.compile(r"^error: (.*)\n\s*--> \w+\.hex:(\d+):", re.M)


class Attempt:
    def __init__(self, i):
        self.i, self.names = i, 0
        way = random.randrange(4)
        self.functions, value = [], CHANGE
        if way == 0:
            value = self.route(value, random.choice([1, 1, 2]))
        else:
            called = None
            for k in range(random.choice([1, 1, 2])):
                params, call = random.choice(PARAMETERS)
                body = self.route("g", random.choice([0, 1, 1, 2]))
                if called:
                    body = f"hold{i}x{k - 1}({called.replace('$e', body)})"
                self.functions.append(f"let hold{i}x{k} = ({params}) => {{\n{body}\n}}")
                called = call
            value = f"hold{i}x{k}({called.replace('$e', value)})"
        if way == 3:
            params, call = random.choice(PARAMETERS)
            self.functions = [
                f"let later{i} = (s, {params}) => {{\n"
                f"let _ = s->Task.spawn(() => ({self.route('g', random.choice([0, 1]))})())\n()\n}}"]
            use = f"for _ in 1 to 8 {{ later{i}(s, {call.replace('$e', CHANGE)}) }}"
        else:
            use = "for _ in 1 to 8 { let _ = s->Task.spawn(() => f()) }"
        made = "" if way == 3 else f"let f = {value}\n"
        self.functions.append(f"let run{i} = () => {{\nlet mut xs = []\n{made}"
                              f"Task.scope(s => {{\n{use}\n}})\nxs->Array.length\n}}")
        self.text = "\n".join(self.functions)

    def route(self, value, steps):
        for _ in range(steps):
            self.names += 1
            value = (random.choice(WAYS).replace("$n", f"{self.i}x{self.names}")
                     .replace("$e", value))
        return value


def check(seed, trial, count=60):
    random.seed(seed)
    attempts = [Attempt(i) for i in range(count)]
    while attempts:
        text, places = program(attempts)
        code, said = trial.build(text)
        if code not in (0, 1) or "internal error" in said or "panicked" in said:
            return [f"hex build: exit {code}:\n{said[-900:]}"]
        refused, others = set(), set()
        for message, line in ERROR.findall(said):
            if int(line) not in places:
                return [f"hex build: an error outside the attempts: {message} (line {line})"]
            (refused if CLOSURE.search(message) else others).add(places[int(line)])
        accepted = [a for a in attempts if a.i not in refused and a.i not in others]
        if accepted:
            return [f"hex accepts a closure that is kept and changes `xs`:\n{a.text}"
                    for a in accepted]
        # An error of another kind may hide what would be found.
        if not others:
            return second_look(attempts, trial)
        attempts = [a for a in attempts if a.i not in others]
    return []


def program(attempts):
    """The program of `attempts`, and the attempt of each line of theirs."""
    lines, places = DECLARATIONS.split("\n"), {}
    for attempt in attempts:
        text = attempt.text.split("\n")
        places.update({len(lines) + k + 1: attempt.i for k in range(len(text))})
        lines += text
    return "\n".join([
        *lines, "pub let main = (_args: array<string>): result<unit, Error.t> => {",
        *(f"Console.log(run{attempt.i}())" for attempt in attempts), "Ok()", "}", ""]), places


def second_look(attempts, trial):
    text, places = program(attempts)
    (trial.folder / "kept.hex").write_text(text)
    code, out, err = trial.run(trial.tools.mutants, "kept", "kept.hex")
    if code != 0:
        return [f"the second look at closures: exit {code}:\n{err[-900:]}"]
    found = {places.get(int(line)) for line in out.split()}
    return [f"the second look misses a closure that is kept and changes `xs`:\n{a.text}"
            for a in attempts if a.i not in found]
