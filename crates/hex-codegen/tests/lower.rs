//! Snapshot tests for lowering to the IR (T35).

use hex_codegen::lower;
use hex_syntax::{parse, SourceFile, Span};
use hex_types::check::Checked;
use hex_types::types::{TyCon, Type};
use hex_types::{check, resolve_program, NoFiles};

/// The IR of a program, or its errors.
fn ir(text: &str) -> String {
    ir_of(text, |_| {})
}

/// [`ir`], with what the type checker found changed by `change`.
fn ir_of(text: &str, change: impl FnOnce(&mut Checked)) -> String {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let mut checked = check(&parsed.module, &mut res);
    let errors: Vec<_> = res.diagnostics.iter().chain(&checked.diagnostics).collect();
    assert!(errors.is_empty(), "{errors:?}");
    change(&mut checked);
    match lower(&file, &parsed.module, &res, &checked) {
        Ok(program) => program.to_string(),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|d| d.render(&file))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

#[test]
fn hello() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/m1/hello.hex");
    insta::assert_snapshot!(ir(&std::fs::read_to_string(path).unwrap()));
}

#[test]
fn instances_and_reference_counts() {
    insta::assert_snapshot!(ir("let id = x => x\n\
         let greet = (name: string) => Console.log(name)\n\
         let twice = (s: string) => {\n  greet(s)\n  greet(s)\n}\n\
         let pick = (a: string, b: string) => a\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let hi = id(\"hi\")\n  twice(hi)\n  let _ = pick(\"a\", \"b\")\n  \
         let n = id(42)\n  let o = Some(\"x\")\n  Ok()\n}\n"));
}

#[test]
fn arithmetic_on_what_is_not_a_number() {
    // The type checker refuses it; if it did not, no code is made that adds
    // two addresses, in any build (D468).
    let text = "let double = (n: int) => n + n\nlet less = (n: int) => -n\n\
        pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
        let _ = double(less(1))\n  Ok()\n}\n";
    for sum in ["n + n", "-n"] {
        let start = text.find(sum).unwrap() as u32;
        let at = Span::new(start, start + sum.len() as u32);
        let said = ir_of(text, |checked| {
            let found = checked.expr_types.insert(at, Type::con(TyCon::String));
            assert!(found.is_some(), "`{sum}` is no expression");
        });
        let wanted = "arithmetic on what is not a number: `string`";
        assert!(said.contains(wanted), "{said}");
    }
}

#[test]
fn labels_and_partial_application() {
    // Parameters are taken positional first, then by label; an optional one
    // arrives as an `option`, and its default is computed in the function.
    insta::assert_snapshot!(ir("let greet = (~name: string, ~greeting=\"Hello\", n: int) => (greeting, name, n)\n\
         let add = (a: int, b: int) => a + b\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let _ = greet(1, ~name=\"a\")\n  let _ = greet(~greeting=\"b\", ~name=\"c\", 2)\n  \
         let add10 = add(10, ...)\n  let _ = add10(1)\n  let first = add(_, 2)\n  let _ = first(3)\n  Ok()\n}\n"));
}

#[test]
fn numbers_and_comparisons() {
    insta::assert_snapshot!(ir(
        "let ints = (a: int, b: u8) => {\n  let x = -a + 2 * a / 3 % 4\n  let y = b +% 1u8 -% 2u8 *% 3u8\n  \
         let small = -128i8\n  x < a\n}\n\
         let floats = (x: int) => {\n  let f = Int.toFloat(x) / -1.5 % 2.0\n  let neg = -f\n  f == neg\n}\n\
         let others = (x: int, a: int) => {\n  let _ = !(x != a)\n  let _ = () == ()\n  'a' < 'b'\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let _ = ints(1, 2u8)\n  let _ = floats(3)\n  let _ = others(4, 5)\n  Ok()\n}\n"
    ));
}

#[test]
fn control_flow_and_reference_counts() {
    insta::assert_snapshot!(ir(
        "let pick = (flag: bool, a: string, b: string) => if flag { a } else { b }\n\
         let rec count = (n: int, acc: int): int => if n == 0 { acc } else { count(n - 1, acc + 1) }\n\
         let first = (o: option<string>) => {\n  let Some(s) = o else { return \"none\" }\n  s\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let mut label = \"start\"\n  let mut i = 0\n  while i < 3 {\n    i = i + 1\n    \
         if i == 2 { continue }\n    label = pick(i > 1 && i < 3, \"x\", label)\n  }\n  \
         for j in 1 to 3 { Console.log(label) }\n  let _ = count(3, 0)\n  \
         let _ = first(Some(\"y\"))\n  Ok()\n}\n"
    ));
}

#[test]
fn records_and_copy_on_write() {
    insta::assert_snapshot!(ir("type inner = {mut city: string, zip: int}\n\
         type outer = {id: int, mut home: inner, age?: int}\n\
         let rename = (o: outer) => {\n  let mut u = o\n  u.home.city = \"Paris\"\n  u\n}\n\
         let build = (city: string) => {\n  let o = {id: 1, home: {city, zip: 2}}\n  \
         let p = {...o, age: 3}\n  (p.home.zip, rename(o))\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let (_, o) = build(\"London\")\n  let _ = o.id\n  Ok()\n}\n"));
}

#[test]
fn switch_as_a_decision_tree() {
    insta::assert_snapshot!(ir(
        "type method = Get | Post | Put\n\
         type route = Home | Page(string) | Write | Missing\n\
         let ok = (p: string) => switch p { | \"/a\" | \"/b\" => true | _ => false }\n\
         let route = (m: method, path: string) => switch (m, path) {\n\
         | (Get, \"/\") => Home\n\
         | (Get, p) if p->ok => Page(p)\n\
         | (Post | Put, _) => Write\n\
         | _ => Missing\n\
         }\n\
         let size = (n: int) => {\n  let label = switch n {\n  | 0 => \"zero\"\n  | 1..9 => \"small\"\n  \
         | _ => \"large\"\n  }\n  label\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let _ = route(Get, \"/\")\n  let _ = size(3)\n  let Some(x) = Some(1) else { return Ok() }\n  Ok()\n}\n"
    ));
}

#[test]
fn derived_eq_ord_and_show() {
    insta::assert_snapshot!(ir(
        "type rec list = Nil | Cons(int, list)\n\
         type shape = Circle({radius: float}) | Square(float) | Empty\n\
         type pair = {name: string, age?: int}\n\
         let same = (a: list, b: list) => a == b\n\
         let before = (a: shape, b: shape) => a < b\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let _ = same(Cons(1, Nil), Nil)\n  let _ = before(Square(1.0), Empty)\n  \
         let _ = compare(1.5, 2.0)\n  let _ = \"a\" != \"b\"\n  \
         Console.log({name: \"Ada\", age: 36})\n  Console.log(Circle({radius: 1.0}))\n  Ok()\n}\n"
    ));
}

#[test]
fn arrays_and_places() {
    insta::assert_snapshot!(ir(
        "type user = {name: string, mut tags: array<string>}\n\
         let first = (xs: array<string>) => switch xs {\n| [] => \"none\"\n| [x] => x\n| [x, ..._] => x\n}\n\
         let tag = (mut u: user, s: string) => {\n  u.tags->Array.push(s)\n  u.tags[0] = s\n  u\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let xs = [\"a\", \"b\"]\n  let mut n = 0\n  for x in xs { n = n + 1 }\n  \
         let _ = first(xs)\n  let _ = tag({name: \"ada\", tags: []}, xs->Array.unsafeGet(1))\n  Ok()\n}\n"
    ));
}

#[test]
fn closures_and_boxes() {
    insta::assert_snapshot!(ir(
        "let apply = (f: int => int, x: int) => f(x)\n\
         let each = (xs: array<int>, f: int => unit) => {\n  for x in xs { f(x) }\n}\n\
         let inc = (x: int) => x + 1\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let step = 2\n  let _ = apply(x => x * step, 3)\n  let _ = apply(inc, 3)\n  \
         let mut total = 0\n  each([1], x => total = total + x)\n  let _ = total\n  Ok()\n}\n"
    ));
}

#[test]
fn a_read_of_a_box_that_a_call_may_change_is_counted() {
    // The closure sets `xs` while `each` still reads what it held, so
    // `main` holds that too, for as long as the call lasts (D421). Not
    // so for `length` before it, which runs no code of the program.
    insta::assert_snapshot!(ir(
        "let each = (f: string => unit, xs: array<string>): unit => {\n  \
         for x in xs { f(x) }\n}\n\
         pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         let mut xs = args\n  let _ = xs->Array.length\n  \
         each(x => xs = [x], xs)\n  \
         let _ = xs->Array.length\n  Ok()\n}\n"
    ));
}

#[test]
fn only_the_stdlib_used() {
    // `Array.map` once per list of types, `Console.log` as a value through
    // a closure; nothing else of `Array` is compiled.
    insta::assert_snapshot!(ir(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let lengths = Array.map([\"a\"], String.length)\n  \
         lengths->Array.forEach(Console.log)\n  Ok()\n}\n"
    ));
}

#[test]
fn try_and_conversions() {
    // `try` with no conversion, through `@deriving(From)`, and into
    // `Error.t`; `main` reports an error.
    insta::assert_snapshot!(ir("type inner = Bad(int)\n\
         @deriving(From)\n\
         type outer = Wrapped(inner)\n\
         let a = (): result<int, inner> => Error(Bad(1))\n\
         let b = (): result<int, outer> => {\n  let n = try a()\n  Ok(n)\n}\n\
         pub let main = (_args: array<string>): result<unit, string> => {\n  \
         let _ = b()\n  let _ = try Error(\"no\")\n  Ok()\n}\n"));
}

#[test]
fn top_level_values() {
    // A global per value, set by `init` in order and released at the end;
    // a generic value is lowered where it is used.
    insta::assert_snapshot!(ir("let base = 40\n\
         let (a, b) = (base + 1, \"two\")\n\
         let none = []\n\
         pub let main = (_args: array<string>): result<unit, string> => {\n  \
         let _ = a\n  let _ = b\n  let ints: array<int> = none\n  Ok()\n}\n"));
}

#[test]
fn task_scope_takes_over_its_closure() {
    // T68 (D31): the runtime takes over the closures of `Task.scope` and
    // `Task.spawn`, so no `dec` follows the call, and calls them through a
    // function of the C convention whose address it is given.
    insta::assert_snapshot!(ir(
        "pub let main = (_args: array<string>): result<unit, string> => {\n  \
         let word = \"hi\"\n  \
         Task.scope(s => s->Task.spawn(() => Console.log(word)))\n  \
         Ok()\n}\n"
    ));
}

#[test]
fn shared_additions_and_modify() {
    // T70 (D56): `n => n + 1` on an `int` is one atomic addition, unless an
    // update holds the lock, when it takes the stdlib's `update`; its
    // overflow panics at the `+`. The closure of `modify` returns its result
    // with its parameter's last value, at every return. A top-level object
    // is shared as it is set, since any task may read it.
    insta::assert_snapshot!(ir("type state = {mut count: int}\n\
         let hits = Shared.make(0)\n\
         pub let main = (_args: array<string>): result<unit, string> => {\n  \
         let _ = hits->Shared.update(n => n + 1)\n  \
         let s = Shared.make({count: 0})\n  \
         let _ = s->Shared.modify((mut v) => {\n    \
         if v.count > 9 { return false }\n    \
         v.count = v.count + 1\n    \
         true\n  })\n  \
         Ok()\n}\n"));
}

#[test]
fn shared_additions_without_calls() {
    // D321 (e3): `n => n + e` is atomic when `e` calls nothing, worked out
    // before the addition; with a call in `e` it takes the lock.
    insta::assert_snapshot!(ir("let work = (i: int): int => i * 3\n\
         pub let main = (_args: array<string>): result<unit, string> => {\n  \
         let s = Shared.make(0)\n  \
         let xs = [1, 2]\n  \
         let _ = s->Shared.update(n => n + xs->Array.unsafeGet(1) * 2)\n  \
         let _ = s->Shared.update(n => n + work(2))\n  \
         Ok()\n}\n"));
}

#[test]
fn channel_receive_loop() {
    // T71: `for x in rx` calls `Channel.receive` each round and stops at
    // `None`; `send` and `take` go to the runtime by the values' kind.
    insta::assert_snapshot!(ir(
        "pub let main = (_args: array<string>): result<unit, string> => {\n  \
         let (tx, rx) = Channel.bounded(2)\n  \
         tx->Channel.send(1.5)\n  \
         for x in rx { Console.log(x) }\n  \
         Ok()\n}\n"
    ));
}

#[test]
fn calls_through_a_trait_are_direct_calls() {
    // T100, D70: `p->Describe.describe` calls the `impl`'s operation for
    // the type, directly, as a call to a plain function does: the two
    // functions below lower to the same body.
    let text = "trait Describe = {\n  let describe: self => string\n}\n\
                type point = {x: int}\n\
                impl Describe for point = {\n  let describe = p => `point ${p.x}`\n}\n\
                let plain = (p: point) => `point ${p.x}`\n\
                let viaTrait = (p: point) => p->Describe.describe\n\
                let viaPlain = (p: point) => p->plain\n\
                pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                Console.log(viaTrait({x: 1}))\n  Console.log(viaPlain({x: 1}))\n  Ok()\n}\n";
    let lowered = ir(text);
    insta::assert_snapshot!(lowered);
    let body = |name: &str| {
        let start = lowered.find(&format!("fn Main.{name}(")).expect(name);
        let end = lowered[start..]
            .find("\n\n")
            .map_or(lowered.len(), |e| start + e);
        lowered[start..end]
            .split_once('\n')
            .map(|(_, body)| body.to_string())
            .unwrap_or_default()
    };
    assert_eq!(
        body("viaTrait").replace("Main.Describe[point].describe", "Main.plain"),
        body("viaPlain")
    );
}

#[test]
fn operators_through_builtin_impls_are_direct_calls() {
    // T101: `==` and `+` on a type with `impl Eq` and `impl Num` call the
    // `impl`'s operations directly, as calls to plain functions do. Inside
    // a record the derived Eq calls it through a function that takes a
    // reference for it, since derived functions count their own (T43).
    let text = "type money = {cents: int}\n\
                impl Eq for money = {\n  let equal = (a, b) => a.cents == b.cents\n}\n\
                impl Num for money = {\n  let add = (a, b) => {cents: a.cents + b.cents}\n  \
                let subtract = (a, b) => a\n  let multiply = (a, b) => a\n  \
                let divide = (a, b) => a\n  let remainder = (a, b) => a\n  let negate = a => a\n}\n\
                let same = (a: money, b: money) => a.cents == b.cents\n\
                let plus = (a: money, b: money) => {cents: a.cents + b.cents}\n\
                let viaImpl = (a: money, b: money) => a + b == b\n\
                let viaPlain = (a: money, b: money) => same(plus(a, b), b)\n\
                type wallet = {m: money}\n\
                let inRecord = (a: wallet, b: wallet) => a == b\n\
                pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                let m = {cents: 1}\n  \
                Console.log(viaImpl(m, m))\n  Console.log(viaPlain(m, m))\n  \
                Console.log(inRecord({m: m}, {m: m}))\n  Ok()\n}\n";
    let lowered = ir(text);
    insta::assert_snapshot!(lowered);
    let body = |name: &str| {
        let start = lowered.find(&format!("fn Main.{name}(")).expect(name);
        let end = lowered[start..]
            .find("\n\n")
            .map_or(lowered.len(), |e| start + e);
        lowered[start..end]
            .split_once('\n')
            .map(|(_, body)| body.to_string())
            .unwrap_or_default()
    };
    assert_eq!(
        body("viaImpl")
            .replace("Main.Num[money].add", "Main.plus")
            .replace("Main.Eq[money].equal", "Main.same"),
        body("viaPlain")
    );
}

#[test]
fn templates_are_written_into_one_string() {
    // R17: a template of many parts, or with numbers in it, is written
    // into one string; a string used for the last time as its start is
    // handed over (`append`, `reserve`), a borrowed one, or one used again
    // in it, is not (`concat`, `start`).
    insta::assert_snapshot!(ir(
        "let line = (id: int, name: string, done: bool) => `{\"id\":${id},\"name\":\"${name}\",\"done\":${done}}`\n\
         let greet = (name: string) => `hello, ${name}`\n\
         let count = (name: string, n: int) => `${name}: ${n}`\n\
         let twice = (n: int) => {\n  let mut s = \"\"\n  for _ in 1 to n { s = `${s}${s}ab` }\n  s\n}\n\
         let many = (a: string, b: string) => `${a}, ${b}; ${a}/${b}.`\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let mut s = \"\"\n  let mut t = \"\"\n  \
         for i in 1 to 3 {\n    s = `${s}ab`\n    t = `${t}${i},`\n  }\n  \
         Console.log(`${s}${t}${line(1, greet(\"a\"), true)}${count(\"n\", 2)}${twice(2)}${many(s, t)}`)\n  Ok()\n}\n"
    ));
}

#[test]
fn reads_from_an_owned_object_are_lent() {
    // R17: an element or a field the function only reads, from an object
    // it owns and still uses afterwards, is read with `peek` and never
    // counted (`total`, `names`). It keeps a reference of its own where it
    // is used after the last use of its owner (`found`), where the owner
    // is changed while it is used (`grown`), and where it is kept
    // (`longest`).
    insta::assert_snapshot!(ir(
        "type item = {name: string, tags: array<string>}\n\
         let total = (n: int) => {\n  let xs = [`a${n}`, `b${n}`]\n  let mut sum = 0\n  \
         for x in xs { sum = sum + String.length(x) }\n  sum\n}\n\
         let names = (n: int) => {\n  let items = [{name: `a${n}`, tags: [`t${n}`]}]\n  let mut sum = 0\n  \
         for it in items {\n    sum = sum + String.length(it.name)\n    \
         for t in it.tags { sum = sum + String.length(t) }\n  }\n  sum\n}\n\
         let found = (n: int) => {\n  let xs = [`a${n}`]\n  \
         for x in xs {\n    if String.length(x) > 1 {\n      Console.log(x)\n      break\n    }\n  }\n}\n\
         let grown = (n: int) => {\n  let mut xs = [`a${n}`]\n  let x = xs->Array.unsafeGet(0)\n  \
         xs->Array.push(x)\n  String.length(x) + Array.length(xs)\n}\n\
         let longest = (n: int) => {\n  let xs = [`a${n}`, `bb${n}`]\n  let mut best = \"\"\n  \
         for x in xs { if String.length(x) > String.length(best) { best = x } }\n  best\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         found(1)\n  Console.log(`${total(1)}${names(2)}${grown(3)}${longest(4)}`)\n  Ok()\n}\n"
    ));
}

#[test]
fn a_release_build_runs_a_for_loop_in_chunks() {
    // What lowering writes is one loop, marked; the LLVM backend makes two
    // of it (T197): a `break` leaves both, and what `rc` releases as the
    // loop ends or goes on is kept.
    let file = SourceFile::new(
        "main.hex",
        "pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         let mut seen = 0\n  for arg in args {\n    if seen == 3 {\n      break\n    }\n    \
         Console.log(arg)\n    seen = seen + 1\n  }\n  \
         for i in 10 downto 1 {\n    Console.log(`${i}`)\n  }\n  Ok()\n}\n",
    );
    let parsed = parse(&file);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let mut program = lower(&file, &parsed.module, &res, &checked).expect("lowers");
    let main = (program.functions.iter())
        .position(|f| f.name == "Main.main")
        .expect("main");
    let marked = program.to_string();
    assert!(marked.contains("loop in chunks"), "{marked}");
    let split = hex_codegen::chunks::split(&program.functions[main]).expect("has loops to split");
    program.functions = vec![split];
    insta::assert_snapshot!(program.to_string());
}

/// The IR of the function `name` in a `--release` build of a program
/// (T200).
fn release_function(text: &str, name: &str) -> String {
    let program = release_program(text);
    let start = program.find(&format!("fn {name}(")).expect("the function");
    let end = start + program[start..].find("\n}\n").expect("its end") + 3;
    program[start..end].to_string()
}

/// The IR of a `--release` build of a program.
fn release_program(text: &str) -> String {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let mut res = resolve_program(&file, &parsed.module, &mut NoFiles);
    let checked = check(&parsed.module, &mut res);
    let errors: Vec<_> = res.diagnostics.iter().chain(&checked.diagnostics).collect();
    assert!(errors.is_empty(), "{errors:?}");
    hex_codegen::lower_release(&file, &parsed.module, &res, &checked)
        .expect("lowers")
        .to_string()
}

#[test]
fn a_release_build_puts_closures_where_they_are_called() {
    // T200: `map` and `forEach` are in `main`, with the code of their
    // closures in the loops. What the first captured, `k`, is read where
    // it is, and the box of `total`, which the second changes, is the
    // one `main` made. No closure is built, and none is called.
    let main = release_function(
        "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let xs = [1, 2, 3]\n  let k = 10\n  let ys = xs->Array.map(x => x * k)\n  \
         let mut total = 0\n  ys->Array.forEach(y => {\n    total = total + y\n  })\n  \
         Console.log(total)\n  Ok()\n}\n",
        "Main.main",
    );
    assert!(!main.contains("call closure"), "{main}");
    assert!(!main.contains("addr "), "{main}");
    assert!(!main.contains("call Array."), "{main}");
    insta::assert_snapshot!(main);
}

#[test]
fn a_release_build_builds_no_object_only_read_field_by_field() {
    // T200, T156: `add` and `dot` are in the loop of `main`, so the three
    // points never leave it, and nothing but a read of a field uses
    // them: none is built, and their fields are variables.
    let main = release_function(
        "type point = {x: int, y: int}\n\
         let add = (a: point, b: point): point => {x: a.x + b.x, y: a.y + b.y}\n\
         let dot = (a: point, b: point): int => a.x * b.x + a.y * b.y\n\
         pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         let mut total = 0\n  for i in 1 to Array.length(args) {\n    \
         let p = add({x: i, y: 1}, {x: 2, y: i})\n    total = total + dot(p, p)\n  }\n  \
         Console.log(total)\n  Ok()\n}\n",
        "Main.main",
    );
    assert_eq!(main.matches("construct").count(), 1, "{main}");
    assert!(
        !main.contains("field") && !main.contains("reset") && !main.contains("call Main."),
        "{main}"
    );
    insta::assert_snapshot!(main);
}

#[test]
fn a_release_build_returns_small_values_without_objects() {
    // T249 (D309): `count` and `twice` return their tag and fields as
    // values, from copies; `count` calls itself as a tail call, and `try`
    // and `switch` read the parts, so `twice` builds no `Ok` or `Error`.
    let text = "type err = Small(int) | Text(string)\n\
         let rec count = (n: int, acc: int): result<int, err> =>\n  \
         if n == 0 { Ok(acc) } else if acc < 0 { Error(Small(n)) } else { count(n - 1, acc + 1) }\n\
         let twice = (n: int): result<int, err> => {\n  \
         let a = try count(n, 0)\n  let b = try count(a, 1)\n  Ok(a + b)\n}\n\
         pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         let mut total = 0\n  for i in 1 to Array.length(args) {\n    \
         switch twice(i) { | Ok(n) => total = total + n | Error(_) => () }\n  }\n  \
         Console.log(total)\n  Ok()\n}\n";
    let count = release_function(text, "Main.count (parts)");
    assert!(count.contains("call Main.count (parts)"), "{count}");
    let twice = release_function(text, "Main.twice (parts)");
    assert!(twice.contains("call Main.count (parts)"), "{twice}");
    assert!(!twice.contains("construct"), "{twice}");
    let main = release_function(text, "Main.main");
    assert!(main.contains("call Main.twice (parts)"), "{main}");
    insta::assert_snapshot!(format!("{count}\n{twice}\n{main}"));
}

#[test]
fn a_release_build_keeps_tail_calls_recursion_and_last_uses() {
    let text = "let rec count = (n: int, acc: int): int => if n == 0 { acc } else { count(n - 1, acc + 1) }\n\
         let from = (n: int): int => count(n, 0)\n\
         let start = (n: int): int => from(n + 1)\n\
         let rec walk = (xs: array<int>, depth: int): int =>\n  \
         if depth == 0 { 0 } else { xs->Array.reduce(0, (acc, x) => acc + x + walk(xs, depth - 1)) }\n\
         let ignore = (_tx: Channel.sender<int>): int => 1\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         let (tx, _rx) = Channel.bounded(1)\n  tx->Channel.send(start(3))\n  \
         Console.log(ignore(tx) + walk([1, 2], 2))\n  Ok()\n}\n";
    // `from` is in `start`, in tail position: its call of `count` is
    // still a call followed by `return`, a tail call (§5). `count` calls
    // itself, so it stays a function.
    let start = release_function(text, "Main.start");
    assert!(start.contains("call Main.count("), "{start}");
    assert!(!start.contains("call Main.from("), "{start}");
    // `reduce` and the closure are in `walk`, which the closure calls: the
    // function is not put in itself.
    let walk = release_function(text, "Main.walk");
    assert!(walk.contains("call Main.walk("), "{walk}");
    assert!(
        !walk.contains("call closure") && !walk.contains("call Array."),
        "{walk}"
    );
    // `ignore` reads nothing of the sender, and is in `main`: the sender
    // is still held up to there, and released there (D31).
    let main = release_function(text, "Main.main");
    assert!(!main.contains("call Main.ignore("), "{main}");
    insta::assert_snapshot!(format!("{start}\n{walk}\n{main}"));
}

#[test]
fn a_release_build_drops_the_bounds_checks_that_cannot_fail() {
    // T203: the counter of each loop stays in the indexes of `xs`, whose
    // length the loop's end (or, counting down, its start) was computed
    // from, so `xs[i]` is read with no test. `ys[i]` keeps its test: its
    // length is another array's. So does `zs[i]` in the last loop, where
    // `zs` is changed in the loop.
    let text = "let both = (xs: array<int>, ys: array<int>): int => {\n  \
         let n = Array.length(xs)\n  let mut t = 0\n  \
         for i in 0 to n - 1 { t = t +% xs->Array.unsafeGet(i) *% ys->Array.unsafeGet(i) }\n  \
         for i in Array.length(xs) - 1 downto 0 { t = t +% xs->Array.unsafeGet(i) }\n  t\n}\n\
         let grows = (zs: array<int>): int => {\n  let mut zs = zs\n  let mut t = 0\n  \
         for i in 0 to Array.length(zs) - 1 {\n    t = t +% zs->Array.unsafeGet(i)\n    \
         if t < 0 { zs->Array.push(t) }\n  }\n  t\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(both([1, 2], [3, 4]) + grows([5]))\n  Ok()\n}\n";
    let both = release_function(text, "Main.both");
    // One panic left, for `ys[i]`.
    assert_eq!(both.matches("panic v").count(), 1, "{both}");
    let grows = release_function(text, "Main.grows");
    assert_eq!(grows.matches("panic v").count(), 1, "{grows}");
    insta::assert_snapshot!(format!("{both}\n{grows}"));
}

#[test]
fn a_release_build_makes_an_array_unique_once_per_loop() {
    // T248: in `fill` the loop only writes, pushes and reads `xs`, so its
    // copy-on-write tests run under a flag that the first sets, once each
    // time the loop starts. In `keeps` the loop also pushes `ys` into
    // `kept`, another reference, so each round still tests `ys`; `kept`
    // is only pushed to, and is tested once.
    let text = "let fill = (n: int): array<int> => {\n  \
         let mut xs = [0]\n  \
         for i in 0 to n - 1 { xs[0] = xs->Array.unsafeGet(0) + i\n    xs->Array.push(i) }\n  xs\n}\n\
         let keeps = (n: int): int => {\n  let mut ys = [0]\n  let mut kept = []\n  \
         for i in 0 to n - 1 { ys[0] = i\n    kept->Array.push(ys) }\n  \
         Array.length(kept)\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Array.length(fill(3)) + keeps(2))\n  Ok()\n}\n";
    // How deep each test is: in the loop's body (6), or under a flag (8).
    let depths = |f: &str| -> Vec<usize> {
        f.lines()
            .filter(|l| l.contains("runtime hex_array_is_unique"))
            .map(|l| l.len() - l.trim_start().len())
            .collect()
    };
    let fill = release_function(text, "Main.fill");
    assert_eq!(depths(&fill), [8, 8], "{fill}");
    let keeps = release_function(text, "Main.keeps");
    assert_eq!(depths(&keeps), [6, 8], "{keeps}");
    insta::assert_snapshot!(format!("{fill}\n{keeps}"));
}

#[test]
fn a_release_build_reads_and_changes_element_fields_without_counting() {
    // The records hold a string, so the array holds pointers to them.
    // T258: `xs[i].y` and `xs[i].x` are read with `peek`, neither reset
    // nor counted, and `xs[i].y = v` takes the record out of the array
    // with `peek` too, its slot's reference with it, before the record is
    // made unique and put back: no `inc` or `dec` in the loop.
    let update = release_function(
        "type point = {id: string, x: int, mut y: int}\n\
         let update = (mut xs: array<point>, n: int): array<point> => {\n  \
         for i in 0 to n - 1 { xs[i].y = (xs->Array.unsafeGet(i).y + xs->Array.unsafeGet(i).x) % 1000 }\n  xs\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(update([{id: \"1\", x: 2, y: 3}], 1)->Array.unsafeGet(0).y)\n  Ok()\n}\n",
        "Main.update",
    );
    let start = update.find("loop").expect("the loop");
    let body = &update[start..update.find("} step").expect("its step")];
    for counted in ["inc ", "reset", "= element ", "dec v0["] {
        assert!(!body.contains(counted), "{counted}: {update}");
    }
    assert_eq!(body.matches("= peek v0[").count(), 3, "{update}");
    insta::assert_snapshot!(update);
    // The code of a closure put in place of its call reads the element it
    // is given where it is: a parameter it only reads is not a counted
    // copy. `find` counts each element once, as it may return it.
    let first = release_function(
        "type point = {id: int, x: int, name: string}\n\
         let first = (ys: array<point>, k: int): int => {\n  let mut xs = ys\n  \
         xs->Array.push({id: 0, x: 0, name: \"\"})\n  switch xs->Array.find(p => p.x > k) {\n  \
         | Some(p) => p.id\n  | None => 0\n  }\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(first([{id: 1, x: 2, name: \"\"}], 1))\n  Ok()\n}\n",
        "Main.first",
    );
    assert!(!first.contains("call closure"), "{first}");
    let start = first.find("loop").expect("the loop");
    let body = &first[start..first.find("} step").expect("its step")];
    assert_eq!(body.matches("= element ").count(), 1, "{first}");
    assert!(!body.contains("inc "), "{first}");
    // `toSorted` is too large to put in place, so it is called in a copy
    // for the code of its comparison (D308), and that code is put in place
    // there: nothing is counted for a comparison.
    let text = "type point = {id: int, key: int, name: string}\n\
         let sorted = (xs: array<point>): array<point> =>\n  \
         xs->Array.toSorted((a, b) => compare(a.key, b.key))\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(sorted([{id: 1, key: 2, name: \"\"}])->Array.unsafeGet(0).id)\n  Ok()\n}\n";
    let sorted = release_function(text, "Main.sorted");
    let copy = "Array.toSorted<point> (for Main.sorted.closure@3:22)";
    assert!(sorted.contains(&format!("call {copy}(")), "{sorted}");
    let sorts = release_function(text, copy);
    for call in ["call closure", "call Main.sorted"] {
        assert!(!sorts.contains(call), "{call}: {sorts}");
    }
    let compared: Vec<&str> = (sorts.lines())
        .skip_while(|l| !l.contains("= peek v"))
        .take_while(|l| !l.contains("if v"))
        .collect();
    assert!(!compared.is_empty(), "{sorts}");
    assert!(
        compared
            .iter()
            .all(|l| !l.contains("inc ") && !l.contains("= element ")),
        "{sorts}"
    );
}

#[test]
fn an_array_of_records_of_numbers_holds_their_fields() {
    // D364: no object is made or counted for an element, and a field is
    // read and written where the array has it: `x` of the record `i` at
    // the word `3 * i + 1`, and `on` at the byte `8 * (3 * i + 2)`.
    let program = |body: &str| {
        format!(
            "type point = {{id: int, mut x: float, on: bool}}
             let f = (mut xs: array<point>, n: int): array<point> => {{
{body}
  xs
}}
             pub let main = (_args: array<string>): result<unit, Error.t> => {{
               Console.log(f([{{id: 1, x: 2.0, on: true}}], 1))
  Ok()
}}
"
        )
    };
    for body in [
        "  for i in 0 to n - 1 { if xs->Array.unsafeGet(i).on { xs[i].x = 1.0 } }",
        "  for i in 0 to n - 1 { xs->Array.push({id: i, x: 0.5, on: false}) }",
        "  xs = xs->Array.filter(p => p.on)->Array.map(p => {...p, x: p.x + 1.0})",
        "  for p in xs { if p.id == n { xs[0] = p } }",
    ] {
        let f = release_function(&program(body), "Main.f");
        for object in ["construct", "call "] {
            assert!(!f.contains(object), "{object}: {f}");
        }
    }
    let f = release_function(
        &program("  for i in 0 to n - 1 { if xs->Array.unsafeGet(i).on { xs[i].x = 1.0 } }"),
        "Main.f",
    );
    insta::assert_snapshot!(f);
    // One with a string, of more than four fields, or of none of its own
    // (a tuple) is an object, to which the array points.
    for ty in [
        "{id: int, name: string}",
        "{a: int, b: int, c: int, d: int, e: int}",
        "(int, int)",
    ] {
        let text = format!(
            "type t = {ty}
let first = (xs: array<t>): t => xs->Array.unsafeGet(0)
             pub let main = (_args: array<string>): result<unit, Error.t> => {{
               Console.log(first([]))
  Ok()
}}
"
        );
        let first = release_function(&text, "Main.first");
        assert!(first.contains("obj = peek v0["), "{first}");
    }
}

#[test]
fn json_of_nested_records_is_written_in_one_text() {
    // The value of a field is written after its key, not as a text of its
    // own that is then copied in.
    let text = "@deriving(Json)
type inner = {n: int}
         @deriving(Json)
type outer = {inner: inner, all: array<inner>}
         let text = (o: outer): string => Json.print(o->Json.toJson)
         pub let main = (_args: array<string>): result<unit, Error.t> => {
           Console.log(text({inner: {n: 1}, all: [{n: 2}]}))
  Ok()
}
";
    let outer = release_function(text, "Json.Codec[record].toJson<outer>");
    for into in ["toJson<inner>.into(", "listed<inner>.into("] {
        assert!(outer.contains(into), "{into}: {outer}");
    }
    let inner = release_function(text, "Json.Codec[record].toJson<inner>.into");
    assert!(inner.contains("hex_json_append_begin"), "{inner}");
    assert!(!inner.contains("hex_json_append_open"), "{inner}");
}

#[test]
fn a_release_build_computes_a_constant_pure_call_once() {
    // T261 (D295): `label` is pure, so `fixed` reads its value from a slot,
    // filled by a function of its own the first time, and the record it
    // was given is no longer built there. `dynamic` passes a variable,
    // and `logged` calls a function that writes to the console: both call
    // as before. `count` gives an `int`, which is not kept.
    let program = "type box = {w: int, label: string}\n\
         let label = (b: box): string => `${b.label}:${Int.toString(b.w)}`\n\
         let fixed = (): string => label({w: 8, label: \"x\"})\n\
         let dynamic = (n: int): string => label({w: n, label: \"x\"})\n\
         let shout = (b: box): string => {\n  Console.log(b.label)\n  label(b)\n}\n\
         let logged = (): string => shout({w: 1, label: \"y\"})\n\
         let count = (b: box): int => b.w + String.length(b.label)\n\
         let counted = (): int => count({w: 2, label: \"z\"})\n\
         pub let main = (args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(fixed())\n  Console.log(dynamic(Array.length(args)))\n  \
         Console.log(logged())\n  Console.log(counted())\n  Ok()\n}\n";
    let fixed = release_function(program, "Main.fixed");
    assert!(fixed.contains("hex_once_ready"), "{fixed}");
    // The record is built only where the slot is filled, in the function
    // that fills it, which the inliner put in the `else`.
    let (read, fill) = fixed.split_once("} else {").expect("an else");
    assert!(!read.contains("construct"), "{fixed}");
    assert!(fill.contains("construct"), "{fixed}");
    for name in ["Main.dynamic", "Main.logged", "Main.counted"] {
        let body = release_function(program, name);
        assert!(!body.contains("hex_once"), "{body}");
    }
    insta::assert_snapshot!(fixed);
}

#[test]
fn long_literals_of_constants_are_tables() {
    // T256 (D241): a literal of more than 64 constants that are no new
    // objects is a table of read-only data, which `hex_array_from` copies
    // into a new array each time; LLVM took 2 ms per element to schedule
    // a store of each. A string's static object and a constructor without
    // fields are stored as they are. A literal of 64 is left as it was,
    // and one with a tuple, a new object each time, is built one by one.
    let list =
        |n: usize, item: &dyn Fn(usize) -> String| (0..n).map(item).collect::<Vec<_>>().join(", ");
    let program = format!(
        "type color = Red | Green | Blue\n\
         let ints = () => [{ints}]\n\
         let words = () => [{words}]\n\
         let colors = () => [{colors}]\n\
         let short = () => [{short}]\n\
         let pairs = () => [{pairs}]\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
         let _ = (ints(), words(), colors(), short(), pairs())\n  Ok()\n}}\n",
        ints = list(65, &|i| format!("{}", i as i64 * 7 - 100)),
        words = list(65, &|i| if i % 2 == 0 {
            format!("\"w{i}\"")
        } else {
            format!("\"a longer word {i}\"")
        }),
        colors = list(65, &|i| ["Red", "Green", "Blue"][i % 3].to_string()),
        short = list(64, &|i| i.to_string()),
        pairs = list(65, &|i| format!("({i}, {i})")),
    );
    let ir = ir(&program);
    let function = |name: &str| {
        let start = ir.find(&format!("fn {name}(")).expect(name);
        let end = ir[start..].find("\n\n").map_or(ir.len(), |e| start + e);
        ir[start..end].to_string()
    };
    for name in ["Main.ints", "Main.words", "Main.colors"] {
        let body = function(name);
        assert!(body.contains("hex_array_from"), "{body}");
        assert!(!body.contains("store"), "{body}");
    }
    for name in ["Main.short", "Main.pairs"] {
        let body = function(name);
        assert!(!body.contains("hex_array_from"), "{body}");
        assert!(body.contains("store"), "{body}");
    }
    let tables: Vec<&str> = ir.lines().filter(|l| l.starts_with("table")).collect();
    assert_eq!(tables.len(), 3, "{ir}");
    insta::assert_snapshot!(format!(
        "{}\n\n{}\n\n{}\n\n{}",
        tables.join("\n"),
        function("Main.ints"),
        function("Main.words"),
        function("Main.colors")
    ));
}

/// The functions of `ir(text)` whose name starts with `prefix`, each from
/// its first line to its closing brace.
fn functions(text: &str, prefix: &str) -> String {
    let program = ir(text);
    let mut out = Vec::new();
    let mut inside = false;
    for line in program.lines() {
        if let Some(name) = line.strip_prefix("fn ") {
            inside = name.starts_with(prefix);
        }
        if inside {
            out.push(line);
            inside = line != "}";
        }
    }
    out.join("\n")
}

#[test]
fn derives_written_in_hex_leave_no_reflection() {
    // T410 (D329): a derive written in Hex is unrolled for the record
    // that asks for it. The instance reads each field in its slot and
    // calls the field type's `encode`; nothing of `Fields`, no array of
    // fields and no closure is left when the program runs, and the code
    // is the code of the same `impl` written by hand.
    let derive = "pub trait Encode = { let encode: self => Json.t }\n\
         impl Encode for int = { let encode = n => Json.int(n) }\n\
         impl Encode for string = { let encode = s => Json.string(s) }\n\
         pub derive Encode for record where 'field: Encode = {\n  \
         let encode = value => Json.object(Fields.map(value, f => (f.name, Encode.encode(f.value))))\n}\n\
         @deriving(Encode)\ntype user = {id: int, name: string}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Json.print(Encode.encode({id: 1, name: \"Ada\"})))\n  Ok()\n}\n";
    let derived = functions(derive, "Main.Encode[record].encode");
    insta::assert_snapshot!(derived);
    let hand = "pub trait Encode = { let encode: self => Json.t }\n\
         impl Encode for int = { let encode = n => Json.int(n) }\n\
         impl Encode for string = { let encode = s => Json.string(s) }\n\
         type user = {id: int, name: string}\n\
         impl Encode for user = {\n  \
         let encode = value => Json.object([(\"id\", Encode.encode(value.id)), (\"name\", Encode.encode(value.name))])\n}\n\
         pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
         Console.log(Json.print(Encode.encode({id: 1, name: \"Ada\"})))\n  Ok()\n}\n";
    let written = functions(hand, "Main.Encode[user].encode");
    let body = |text: &str| text.lines().skip(1).collect::<Vec<_>>().join("\n");
    assert_eq!(body(&derived), body(&written), "{derived}\n\n{written}");
}

#[test]
fn a_top_level_value_is_computed_before_it_is_read() {
    // An `impl` or a derive reads what no name in the value tells of. Each
    // of these read a null reference, or a number that was 0 and then 42.
    let main = "pub let main = (_args: array<string>): result<unit, Error.t> => Ok()\n";
    let later = "let later = [40, 2]->Array.reduce(0, (a, b) => a + b)\n";
    let wrong = [
        format!(
            "trait Go = {{ let go: self => int }}\nlet early = Go.go(3)\n{later}\
             impl Go for int = {{ let go = _ => later }}\n"
        ),
        format!(
            "type t = {{a: int}}\nlet early = `${{{{a: 1}}}}`\n{later}\
             impl Show for t = {{ let show = _ => `${{later}}` }}\n"
        ),
        // Through a generic function, and in a value without a name.
        format!(
            "trait Go = {{ let go: self => int }}\nlet twice = x => Go.go(x) + Go.go(x)\n\
             let _ = twice(3)\n{later}impl Go for int = {{ let go = _ => later }}\n"
        ),
        // Nothing says that the closure is not called before `later`.
        format!(
            "trait Go = {{ let go: self => int }}\nlet early = [() => Go.go(3)]\n{later}\
             impl Go for int = {{ let go = _ => later }}\n"
        ),
    ];
    let errors: Vec<String> = (wrong.iter())
        .map(|program| ir(&format!("{program}{main}")))
        .collect();
    insta::assert_snapshot!(errors.join("\n"));
    let right = ir(&format!(
        "trait Go = {{ let go: self => int }}\n{later}\
         impl Go for int = {{ let go = _ => later }}\nlet early = Go.go(3)\n{main}"
    ));
    assert!(right.contains("fn init"), "{right}");
}

#[test]
fn a_generic_value_is_not_made_of_itself() {
    // It is made at each use, so the compiler went on without end: in an
    // `impl` of a type with parameters, and in a derive.
    let program = |body: &str, ty: &str| {
        format!(
            "trait Zero = {{ let zero: self }}\ntrait One = {{ let one: self }}\n\
             trait Look = {{ let look: self => string }}\n{body}\n\
             let use = (x: {ty}) => {{\n  let _ = x\n  ()\n}}\n\
             pub let main = (_args: array<string>): result<unit, Error.t> => {{\n  \
             let zero: {ty} = Zero.zero\n  use(zero)\n  Ok()\n}}\n"
        )
    };
    let two = "type two<'a> = Two(array<'a>)\n";
    let twice = "pub let main = (_args: array<string>): result<unit, Error.t> => {\n  \
                 let a: page<int> = {item: 1}\n  let b: page<string> = {item: \"b\"}\n  \
                 Console.log(`${Look.look(a)} ${Look.look(b)}`)\n  Ok()\n}\n";
    let wrong = [
        program(
            &format!("{two}impl Zero for two<'a> = {{ let zero = Zero.zero }}"),
            "two<int>",
        ),
        // Through another value, and in a closure that is made at once.
        program(
            &format!(
                "{two}impl Zero for two<'a> = {{ let zero = One.one }}\n\
                 impl One for two<'a> = {{ let one = Zero.zero }}"
            ),
            "two<int>",
        ),
        program(
            "type rec page<'a> = {xs: array<'a>, make: () => page<'a>}\n\
             impl Zero for page<'a> = { let zero = {xs: [], make: () => Zero.zero} }",
            "page<int>",
        ),
        // At types that grow.
        program(
            "type rec nest<'a> = {inner: option<nest<array<'a>>>, xs: array<'a>}\n\
             impl Zero for nest<'a> = { let zero = {inner: Some(Zero.zero), xs: []} }",
            "nest<int>",
        ),
        // At two types, told once.
        format!(
            "trait Look = {{ let look: self => string }}\n\
             derive Look for record = {{\n  let look = Look.look\n}}\n\
             @deriving(Look)\ntype page<'a> = {{item: 'a}}\n{twice}"
        ),
    ];
    let errors: Vec<String> = wrong.iter().map(|program| ir(program)).collect();
    insta::assert_snapshot!(errors.join("\n"));
}

#[test]
fn a_generic_function_that_reads_a_record_is_called_with_one() {
    // A function without types passes the record it is given on to
    // `Flag.parse` or `Sql.rows`, for which the compiler writes code from
    // the record. A call that says no record, or one that derives nothing,
    // was told that this "cannot be compiled yet".
    let flags = |call: &str| {
        let program = r#"@deriving(Flag)
type options = {port: int}
type plain = {port: int}

let read = (args, defaults): unit =>
  switch defaults {
  | Some(defaults) => Console.log(Flag.parse(args, ~defaults))
  | None => ()
  }

pub let main = (args: array<string>): result<unit, Error.t> => {
  let full: options = {port: 1}
  let bare: plain = {port: 1}
  read(args, CALL)
  Ok()
}
"#;
        ir(&program.replace("CALL", call))
    };
    let rows = |call: &str| {
        let program = r#"type plain = {port: int}

let same = (rs, row): bool => rs->Sql.rows == Ok([row])

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let bare: plain = {port: 1}
  let rs: Sql.resultSet = {columns: [], rows: [], rowsAffected: 0, lastInsertRowid: None}
  Console.log(same(rs, CALL))
  Ok()
}
"#;
        ir(&program.replace("CALL", call))
    };
    let right = flags("Some(full)");
    assert!(right.contains("Flag.parse<options>"), "{right}");
    let errors = [
        flags("None"),
        flags("Some(bare)"),
        flags("Some(3)"),
        rows("bare"),
        rows("panic(\"no row\")"),
    ];
    insta::assert_snapshot!(errors.join("\n"));
}

#[test]
fn code_that_never_runs_has_no_blocks_and_no_closures() {
    // The code after a `panic` or a `return`, as deep as it goes, is left
    // out, and what stands for the value has the type that is expected.
    insta::assert_snapshot!(ir(r#"let half = (n: int): int => {
  let x: int = panic("not written yet")
  if n > 7 {
    let add = (k: int) => x + k
    add(n)
  } else {
    n
  }
}
let early = (n: int): int => {
  if n > 5 {
    let xs: array<string> = return 2
    for x in xs {
      let show = () => Console.log(x)
      show()
    }
  }
  n
}
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let _ = half(early(1))
  Ok()
}
"#));
}
