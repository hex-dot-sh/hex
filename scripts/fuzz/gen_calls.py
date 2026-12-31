"""Calls of the standard library with extreme arguments, for
scripts/fuzz/fuzz.py.

The signatures are read from `lib/`, and each parameter gets a value of its
type: the largest numbers, NaN, text with every kind of character, empty and
nested containers. Nothing is known of what a call gives, only that it gives
something, and the same in both builds: a `panic` is taken by
`Task.isolate`, and anything else that ends the program is a bug.

A call whose arguments do not fit after all, as for a type that this does not
know well, is left out by the compiler's errors.
"""
import pathlib
import random
import re

LIBRARY = pathlib.Path(__file__).resolve().parent.parent.parent / "lib"
CORE = ["Array", "Bytes", "Char", "Iter", "Json", "Map", "Math", "Option", "Result", "Set",
        "String"]
BUILT_IN = ["Compress", "Crypto", "Date", "Duration", "Jwt", "Markdown", "Mime", "Path", "Regex",
            "Toml", "Url"]
INTEGERS = {"Int": 64, "I8": 8, "I16": 16, "I32": 32, "I64": 64, "I128": 128,
            "U8": 8, "U16": 16, "U32": 32, "U64": 64, "U128": 128}
# `Iter.fromChannel` waits for a sender, and `unwind` ends a task.
LEFT_OUT = {"Iter.fromChannel", "Task.unwind"}
# What gives something else at each run.
BY_CHANCE = re.compile(r"Crypto|Math\.random|Date\.(make|now)|Shared")

TEXTS = [
    '""', '"a"', '"héllo wörld"', '"👨‍👩‍👧 e\\u{301}"', '"\\u{0}"', f'"{"a" * 51}"', '"a,b,,c"',
    '"-12.5e300"', '"2024-02-30T25:61:61Z"', '"../..//x/./"', '"http://[::1]:99999/a?b=c#d"',
    '"(a+)+$"', '"[[[[{\\"a\\": 1e999}"', '"\\u{10FFFF}\\u{7F}\\n\\t"', '"%zz%C3%28"',
    '"# h\\n* [a](b)\\n```x"', '"eyJhbGciOiJub25lIn0.e30."', '"{\\"keys\\": [{\\"kty\\": 1}]}"',
    '"a = 1\\n[b]\\nc = [1, {d = 2.5}]"']
INTS = ["0", "1", "-1", "2", "7", "63", "64", "65", "255", "256", "(-9223372036854775807 - 1)",
        "9223372036854775807", "4611686018427387904", "-4611686018427387905", "1000000"]
FLOATS = ["0.0", "-0.0", "1.5", "Float.nan", "Float.infinity", "-Float.infinity", "1e308",
          "5e-324", "9.3e18", "-1e30"]
BYTES = ["Bytes.alloc(0)", "Bytes.alloc(32)", "Bytes.alloc(70)",
         "Bytes.fromArray([255u8, 0u8, 128u8, 1u8])", "Bytes.fromString($string)",
         "Compress.gzip(Bytes.fromString($string))", "Crypto.sha256(Bytes.alloc(3))"]
# A million rounds for each of a million bytes take hours, here as in Node.
ROUNDS = ["-1", "0", "1", "2", "1000"]
# How to make a value of a type; `$x` is a value of the type `x`.
MAKERS = {
    "string": TEXTS,
    "int": INTS,
    "float": FLOATS,
    "f32": ["0.0f32", "1.5f32", "3.4e38f32"],
    "bool": ["true", "false"],
    "unit": ["()"],
    "char": ["'a'", "'\\u{0}'", "'é'", "'👍'", "'\\u{10FFFF}'"],
    "bytes": BYTES,
    "Bytes.t": BYTES,
    "Bytes.encoding": ["Bytes.Utf8", "Bytes.Hex", "Bytes.Base64", "Bytes.Latin1"],
    "Duration.t": ["Duration.milliseconds($int)", "Duration.hours($int)"],
    "Date.t": [f"Date.fromTime({ms})" for ms in (
        "0", "-1", "1700000000000", "8640000000000000", "-8640000000000000", "$int")],
    "Url.t": ['must(Url.parse("http://u:p@ex.com:81/a/b?x=1&y#z"))',
              'must(Url.parse("mailto:a@b"))', 'must(Url.parse("file:///a/%2e/b"))',
              'must(Url.parse("https://ü.example/?q=%zz"))'],
    "Url.searchParams": ["Url.searchParams($Url.t)"],
    "Regex.t": [f'must(Regex.make("{pattern}"))' for pattern in (
        "", "a", "(?<n>a+)|(b)?", "^|$", ".", "é*", "\\\\b", "[^a-z]+")],
    "Json.t": ["Json.null", "Json.int($int)", "Json.float($float)", "Json.string($string)",
               "Json.array([1, 2], Json.int)", 'Json.object([("a", Json.bool(true))])',
               'must(Json.parse("{\\"a\\": [1, 2.5e9, null, {\\"b\\": \\"c\\"}]}"))'],
    "Toml.t": ["Toml.string($string)", "Toml.int($int)", "Toml.float($float)",
               "Toml.table([($string, Toml.int(1)), ($string, Toml.bool(true))])",
               "Toml.array([1, 2], Toml.int)", 'must(Toml.parse("a = 1\\nb = {c = [1, 2]}"))'],
    "Crypto.key": ["Crypto.generateKey()", "must(Crypto.key(Bytes.alloc(32)))"],
    "Crypto.publicKey": ["Crypto.ed25519KeyPair().publicKey"],
    "Crypto.privateKey": ["Crypto.ed25519KeyPair().privateKey"],
    "Crypto.P256.publicKey": ["Crypto.P256.keyPair().publicKey"],
    "Crypto.P256.privateKey": ["Crypto.P256.keyPair().privateKey"],
    "Jwt.keySet": ['Jwt.keySet([($string, $Jwt.verifyingKey)])', "Jwt.keySet([])"],
    "Jwt.signingKey": ["Jwt.SignEdDsa($Crypto.privateKey)", "Jwt.SignEs256($Crypto.P256.privateKey)"],
    "Jwt.verifyingKey": ["Jwt.VerifyEdDsa($Crypto.publicKey)",
                         "Jwt.VerifyEs256($Crypto.P256.publicKey)"],
    "Jwt.jwtError": ["Jwt.Expired", "Jwt.UnknownKey(None)", "Jwt.Malformed($string)"],
    "Regex.regexError": ["Regex.InvalidPattern($string)"],
    "Toml.parseError": ["{ let e: Toml.parseError = {line: $int, column: $int, message: $string}"
                        "\ne }"],
    "Markdown.t": ["Markdown.parse($string)"],
    "Date.zoneError": ["Date.UnknownZone($string)"],
    "Crypto.cryptoError": ["Crypto.DecryptionFailed", "Crypto.InvalidKey($string)"],
    "Compress.compressError": ["Compress.TooLarge($int)", "Compress.UnexpectedEnd"],
    "Compress.Compressor.t": ["Compress.createGzip()", "Compress.createBrotliCompress(~quality=1)"],
    "Compress.Decompressor.t": ["Compress.createGunzip()", "Compress.createInflateRaw()"],
}
# What a call gives, where nothing else says it.
GIVES = {"Json.fromJson": "result<array<int>, Json.decodeError>",
         "Jwt.verify": "result<Json.t, Jwt.jwtError>"}


def parts(text):
    """`text` at its commas outside brackets."""
    out, depth, start = [], 0, 0
    for i, c in enumerate(text):
        if c in "(<{[":
            depth += 1
        elif c in ")}]" or (c == ">" and text[i - 1] != "="):
            depth -= 1
        elif c == "," and depth == 0:
            out.append(text[start:i])
            start = i + 1
    return [part for part in (each.strip() for each in [*out, text[start:]]) if part]


def closing(text):
    """Where the bracket that `text` starts with closes."""
    depth = 0
    for i, c in enumerate(text):
        depth += (c == "(") - (c == ")")
        if depth == 0:
            return i
    raise ValueError(text)


class Signature:
    """A function `name` of `module`; its parameters are (label or None,
    type or None, whether it may be left out)."""

    def __init__(self, module, name, params, changed):
        self.module, self.name = module, f"{module}.{name}"
        self.params = params
        self.changed = changed      # the place of a parameter it changes


def parameter(text, typed_only):
    """One parameter of a signature, or None for a pattern with no type."""
    labeled = re.match(r"~(\w+)(?::\s*(.*?))?(=(?!>).*)?$", text)
    if labeled:
        label, t, default = labeled.groups()
        # `~base: option<string>=?` takes a `string`.
        return label, t[len("option<"):-1] if default == "=?" else t, default is not None
    if typed_only:
        return None, text, False
    named = re.match(r"(?:mut )?\w+: (.*)$", text)
    return (None, named[1], False) if named else None


def signatures(path, module):
    """The `pub` functions of a file, those of its nested modules too."""
    text = re.sub(r"/\*\*.*?\*/", "", path.read_text(), flags=re.S)
    text = re.sub(r"^\s*//.*$", "", text, flags=re.M)
    out = []
    for block in re.finditer(r"^pub module (\w+) = \{\n(.*?)^\}", text, re.M | re.S):
        out += functions(re.sub("^  ", "", block[2], flags=re.M), f"{module}.{block[1]}")
    return out + functions(text, module)


def functions(text, module):
    out = []
    for found in re.finditer(r"((?:^@.*\n)*)^pub let (\w+)(:| =) ", text, re.M):
        changed = re.search(r"@inout\((\d+)\)", found[1])
        rest = text[found.end():]
        declared = found[3] == ":"
        if declared:
            rest = " ".join(re.split(r"\n(?=\S)|\n\n", rest)[0].split())
        if not rest.startswith("("):
            if not declared or "=>" not in rest:
                continue
            rest = f"({rest.replace(' =>', ') =>', 1)}"
        end = closing(rest)
        if declared and not rest[end + 1:].startswith(" =>"):
            continue
        params = [parameter(each, declared) for each in parts(" ".join(rest[1:end].split()))]
        if None not in params:
            out.append(Signature(module, found[2], params, changed and int(changed[1])))
    return out


def every_signature():
    out = []
    for module in CORE:
        out += signatures(LIBRARY / f"core/{module}.hex", module)
    for module in BUILT_IN:
        out += signatures(LIBRARY / f"hex/{module}.hex", module)
    for module in INTEGERS:
        out += signatures(LIBRARY / "core/integer.hex", module)
    out += signatures(LIBRARY / "core/float.hex", "Float")
    return [each for each in out if each.name not in LEFT_OUT]


def number(module):
    bits, signed = INTEGERS[module], module[0] == "I"
    low, high = (-(1 << bits - 1), (1 << bits - 1) - 1) if signed else (0, (1 << bits) - 1)
    suffix = "" if module == "Int" else module.lower()
    value = random.choice([low, high, low + 1, high - 1, 0, 1, 2, 7, bits - 1])
    return f"(-{-value - 1}{suffix} - 1{suffix})" if value < 0 else f"{value}{suffix}"


def value(t, module, depth=0):
    """A value of the type `t`, written in `module`, or None."""
    t = t.strip().replace("{t}", "SELF")
    if t == "SELF":
        return number(module) if module in INTEGERS else random.choice(FLOATS)
    if t.capitalize() in INTEGERS and t != "int":
        return number(t.capitalize())
    if t.startswith("t<"):
        t = f"{module}.{t}"
    for name in (t, f"{module}.{t}", f"{module.split('.')[0]}.{t}"):
        if name in MAKERS:
            return fill(random.choice(MAKERS[name]), module, depth)
    if re.fullmatch(r"'\w+", t):
        # `'v` is another type than the rest, where a function has two.
        return str(random.randrange(9)) if t == "'v" else f'"a value in the heap {random.randrange(4)}"'
    if depth > 3:
        return None
    if "=>" in t and not t.startswith("("):
        given = value(t.split("=>", 1)[1], module, depth + 1)
        return given and f"(_ => {given})"
    if t.startswith("("):
        end = closing(t)
        if t[end + 1:].strip().startswith("=>"):
            given = value(t[end + 1:].strip()[2:], module, depth + 1)
            return given and f"(({', '.join('_' for _ in parts(t[1:end]))}) => {given})"
        held = [value(each, module, depth + 1) for each in parts(t[1:end])]
        return None if None in held else f"({', '.join(held)})"
    return container(t, module, depth)


def container(t, module, depth):
    found = re.fullmatch(r"([\w.]+)<(.*)>", t)
    if not found:
        return None
    kind, inside = found[1], parts(found[2])
    if kind == "option" and random.random() < .3:
        return "None"
    if kind in ("option", "result"):
        i = random.randrange(len(inside))
        held = value(inside[i], module, depth + 1)
        return held and f"{'Some' if kind == 'option' else ['Ok', 'Error'][i]}({held})"
    make = {"array": "{}", "Iter.t": "Iter.fromArray({})", "Set.t": "Set.fromArray({})",
            "Map.t": "Map.fromEntries({})"}.get(kind)
    if not make:
        return None
    item = f"({', '.join(inside)})" if len(inside) > 1 else inside[0]
    items = [value(item, module, depth + 1) for _ in range(random.choice([0, 1, 2, 3, 5]))]
    return None if None in items else make.format(f"[{', '.join(items)}]")


def fill(text, module, depth):
    """`text` with a value for each `$type` in it."""
    return re.sub(r"\$([\w.]+\w)", lambda found: value(found[1], module, depth), text)


def call(signature):
    """The statements of one call, or None when a value cannot be made."""
    args, before, place = [], "", 0
    for label, t, optional in signature.params:
        if optional and random.random() < .4:
            continue
        if label == "iterations":
            given = random.choice(ROUNDS)
        else:
            given = value(t, signature.module) if t else random.choice(INTS)
        if given is None:
            if optional:
                continue
            return None
        if label is None:
            if place == signature.changed:
                before, given = f"let mut changed = {given}\n", "changed"
            place += 1
        args.append(f"~{label}={given}" if label else given)
    use = "use" if BY_CHANCE.search(before + signature.name + "".join(args)) else "show"
    gives = f": {GIVES[signature.name]}" if signature.name in GIVES else ""
    return f"{before}let given{gives} = {signature.name}({', '.join(args)})\n{use}(given)"


HEAD = """let use = (_x: 'a) => ()
let show = (x: 'a): unit where 'a: Show => Console.log(`${x}`)
let must = (r: result<'a, 'e>): 'a => switch r {
| Ok(v) => v
| Error(_) => panic("no value")
}
pub let main = (_args: array<string>): result<unit, Error.t> => {"""


def program(calls):
    """The program, and the call that each of its lines is of."""
    lines, places = HEAD.split("\n"), {}
    for i, text in enumerate(calls):
        added = (f'Console.error("#{i}")\nswitch Task.isolate(() => {{\n{text}\n}}) {{\n'
                 "| Ok() => ()\n| Error(p) => Console.log(p.message)\n}").split("\n")
        places.update({len(lines) + k + 1: i for k in range(len(added))})
        lines += added
    return "\n".join([*lines, "Ok()", "}", ""]), places


def check(seed, trial, count=30):
    known = every_signature()
    random.seed(seed)
    calls = []
    while len(calls) < count:
        calls += [text for text in [call(random.choice(known))] if text]
    while True:
        source, places = program(calls)
        code, said = trial.build(source)
        if code == 0:
            break
        wrong = {places.get(int(line)) for line in re.findall(
            r"^error: .*\n\s*--> program\.hex:(\d+):", said, re.M)}
        if code != 1 or not wrong or None in wrong or "internal error" in said:
            return [f"hex build: exit {code}:\n{said[-900:]}"]
        calls = [text for i, text in enumerate(calls) if i not in wrong]
    found, printed = [], []
    for release in (False, True):
        name = f"hex build{' --release' if release else ''}"
        if release:
            wrong = trial.build_problem(*trial.build(source, release=True))
            if wrong:
                found.append(f"{name}: {wrong}")
                continue
        code, out, err = trial.run(trial.folder / "program")
        printed.append(out)
        # The system gives no memory for an array that large, which ends
        # any program; it says so and exits as for a `panic`.
        if code == 0 or (code == 101 and err.endswith("panic: out of memory\n")):
            continue
        last = re.findall(r"^#(\d+)", err, re.M)
        at = calls[int(last[-1])] if last else "the start"
        ended = "it did not end" if code is None else f"it exited with {code}"
        found.append(f"{name}: {ended} at\n{at}\n{err[-300:]}")
    if not found and printed[0] != printed[1]:
        for debug, release in zip(*(text.splitlines() for text in printed)):
            if debug != release:
                return [f"hex build prints {debug}\nhex build --release {release}"]
    return found
