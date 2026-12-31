//! Snapshot tests for type inference.

use hex_syntax::ast::{ExprKind, ItemKind, ParamKind, PatternKind};
use hex_syntax::{parse, SourceFile};
use hex_types::types::collect_vars;
use hex_types::{check, check_main, resolve, resolve_program, DirLoader, Printer};

/// `name: type` for each top-level binding, then every error, rendered.
fn dump(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    if let Some(d) = parsed.diagnostics.first() {
        panic!("parse error:\n{}", d.render(&file));
    }
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    // A type from a stdlib module is shown with it: `Error.t`.
    let type_name = |id| res.type_path(id, 0);
    let mut out = String::new();
    for item in &parsed.module.items {
        let names = match &item.kind {
            ItemKind::Let(binding) => match &binding.pattern.kind {
                PatternKind::Var(name) => vec![name.clone()],
                _ => Vec::new(),
            },
            ItemKind::LetRec(bindings) => bindings.iter().map(|b| b.name.clone()).collect(),
            ItemKind::LetDecl { name, .. } => vec![name.clone()],
            _ => Vec::new(),
        };
        for name in names {
            let id = res.bindings[&name.span];
            let scheme = &checked.def_types[&id];
            let ty = Printer::new(&type_name)
                .with_names(checked.var_names.clone())
                .print_scheme(scheme);
            out.push_str(&format!("{}: {ty}\n", name.text));
        }
    }
    let files: Vec<&SourceFile> = std::iter::once(&file)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    for diagnostic in res.diagnostics.iter().chain(&checked.diagnostics) {
        out.push('\n');
        out.push_str(&diagnostic.render_files(&files));
    }
    out
}

#[test]
fn literals() {
    insta::assert_snapshot!(dump(
        "let a = 42\nlet b = 3.14\nlet c = \"hi\"\nlet d = 'x'\nlet e = true\nlet f = ()\n\
         let g = 7i32\nlet h = 255u8\nlet i = 1.5f32\nlet j = `n = ${a}`\nlet k = -1\n"
    ));
}

#[test]
fn tuples_arrays_and_indexing() {
    insta::assert_snapshot!(dump(
        "let t = (1, \"a\", true)\nlet xs = [1, 2, 3]\nlet empty = []\nlet nested = [[1], []]\n\
         let first = xs[0]\nlet pair = (xs, t)\n"
    ));
}

#[test]
fn functions_and_calls() {
    insta::assert_snapshot!(dump(
        "let add = (a: int, b: int): int => a + b\n\
         let three = add(1, 2)\n\
         let inc = x => x + 1\n\
         let four = inc(3)\n\
         let apply = (f, x) => f(x)\n\
         let compose = (f, g) => x => g(f(x))\n\
         let unit = () => ()\n\
         let piped = 3->inc\n\
         let piped2 = 1->add(2)\n"
    ));
}

#[test]
fn blocks_lets_and_if() {
    insta::assert_snapshot!(dump(
        "let total = {\n  let base = 100\n  let tax = base * 2 / 10\n  base + tax\n}\n\
         let sign = n => if n < 0 { \"negative\" } else if n == 0 { \"zero\" } else { \"positive\" }\n\
         let log = (s: string) => ()\n\
         let maybe = (b: bool) => if b { log(\"yes\") }\n\
         let empty = {}\n\
         let (x, y) = (1, \"two\")\n"
    ));
}

#[test]
fn prelude_constructors() {
    insta::assert_snapshot!(dump(
        "let a = Some(1)\nlet b = None\nlet c = Ok(\"x\")\nlet d = Error(42)\nlet e = Ok()\n\
         let f = (n: int): option<int> => if n > 0 { Some(n) } else { None }\n\
         let g = (s: string): result<int, string> => Error(s)\n\
         let h = () => panic(\"no\")\n"
    ));
}

#[test]
fn recursion() {
    insta::assert_snapshot!(dump(
        "let rec fib = (n: int): int => if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n\
         let rec isEven = n => n == 0 || isOdd(n - 1)\nand isOdd = n => n != 0 && isEven(n - 1)\n"
    ));
}

#[test]
fn annotations() {
    insta::assert_snapshot!(dump(
        "let a: int = 1\nlet b: array<string> = []\nlet c: (int, bool) = (1, true)\n\
         let d: int => int = x => x\nlet e: option<'a> = None\nlet f: unit = ()\n"
    ));
}

#[test]
fn mismatches_point_at_both_sides() {
    insta::assert_snapshot!(dump(
        "let a: int = \"hello\"\n\
         let b = if true { 1 } else { \"one\" }\n\
         let c = [1, \"two\", 3]\n\
         let d = 1 + \"x\"\n\
         let add = (a: int, b: int) => a + b\n\
         let e = add(1, \"2\")\n\
         let f = (n: int): string => n\n\
         let g = if 1 { 2 } else { 3 }\n\
         let h = true && 1\n"
    ));
}

#[test]
fn coalesce() {
    // D409. `f(x)? ?? b`: the error of a `result` leaves the function, and
    // `??` gives the value for its `None`.
    insta::assert_snapshot!(dump(
        "let infer = o => o ?? 0\n\
         let pick = (a, b) => a ?? b\n\
         let chain = (a: option<int>, b: option<int>) => a ?? b ?? 0\n\
         let find = (id: int): result<option<string>, string> => if id > 0 { Ok(None) } else { Error(\"no\") }\n\
         let name = (id: int): result<string, string> => Ok(try find(id) ?? \"guest\")\n\
         let twice = (r: result<result<int, string>, string>): result<int, string> => Ok(try (try r))\n\
         let early = (o: option<int>): string => {\n  let n = o ?? return \"none\"\n  `${n}`\n}\n\
         let inner = (o: option<option<int>>) => o ?? None\n"
    ));
}

#[test]
fn coalesce_errors() {
    insta::assert_snapshot!(dump(
        "let dropped = (r: result<int, string>) => r ?? 0\n\
         let old = (r: result<result<int, string>, string>, n: int) => r?? n\n\
         let always = (n: int) => n ?? 0\n\
         let both = (a: option<int>, b: option<int>) => a ?? b\n\
         let grown = (age: option<int>) => age ?? 0 > 17\n\
         let other = (n: option<int>) => n ?? \"zero\"\n"
    ));
}

#[test]
fn catch() {
    // D410: the cases match the error, and give the type of `Ok` or leave.
    insta::assert_snapshot!(dump(
        "type e = Empty | Bad(string)\n\
         type color = Red | Blue\n\
         let all = (r: result<int, e>) => try r catch {\n| Empty => 0\n| Bad(s) => String.length(s)\n}\n\
         let leave = (r: result<int, e>): option<int> => {\n  let n = try r catch {\n  | _ => return None\n  }\n  Some(n)\n}\n\
         let infer = r => try r catch {\n| Empty => 1\n| Bad(_) => 2\n}\n\
         let hint = (r: result<color, string>) => try r catch {\n| _ => Blue\n}\n\
         let top = try Int.parse(\"1\")->Option.okOr(\"no\") catch {\n| _ => 0\n}\n"
    ));
}

#[test]
fn catch_errors() {
    insta::assert_snapshot!(dump(
        "type e = Empty | Bad(string)\n\
         let missing = (r: result<int, e>) => try r catch {\n| Empty => 0\n}\n\
         let other = (r: result<int, e>) => try r catch {\n| Empty => \"zero\"\n| _ => 1\n}\n\
         let option = (o: option<int>) => try o catch {\n| Empty => 0\n}\n\
         let useless = (r: result<int, e>) => try r catch {\n| _ => 0\n| Empty => 1\n}\n\
         let whole = (r: result<int, e>) => try r catch {\n| Error(_) => 0\n}\n"
    ));
}

#[test]
fn call_errors() {
    insta::assert_snapshot!(dump(
        "let add = (a: int, b: int) => a + b\n\
         let a = add(1)\n\
         let b = add(1, 2, 3)\n\
         let n = 5\n\
         let c = n(1)\n\
         let d = Some(1, 2)\n"
    ));
}

#[test]
fn if_without_else_must_be_unit() {
    insta::assert_snapshot!(dump("let f = (b: bool) => {\n  if b { 1 }\n  ()\n}\n"));
}

#[test]
fn infinite_type() {
    insta::assert_snapshot!(dump("let f = x => x(x)\nlet g = xs => [xs, [xs]]\n"));
}

#[test]
fn type_argument_counts() {
    insta::assert_snapshot!(dump(
        "let a: array = []\nlet b: int<string> = 1\nlet c: result<int> = Ok(1)\n"
    ));
}

#[test]
fn indexing_errors() {
    insta::assert_snapshot!(dump(
        "let a = 5[0]\nlet xs = [1, 2]\nlet b = xs[\"0\"]\nlet n: int = xs[0]\n"
    ));
}

#[test]
fn no_cascade_after_unknown_name() {
    insta::assert_snapshot!(dump(
        "let a = unknown + 1\nlet b = a(2)\nlet c: string = a\n"
    ));
}

#[test]
fn m1_examples_check() {
    // `examples/todo-api` is the target of M2: it needs Http, Json and
    // `@deriving(Json)`, so it is checked from M2 on.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for dir in ["examples/m1"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|ext| ext != "hex") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let file = SourceFile::new(path.display().to_string(), text);
            let module = parse(&file).module;
            // Each file is a main file, loading the modules it uses (D14).
            let mut loader = DirLoader::beside(path.parent().unwrap().to_path_buf());
            let mut res = resolve_program(&file, &module, &mut loader);
            let checked = check(&module, &mut res);
            let files: Vec<&SourceFile> = std::iter::once(&file)
                .chain(res.files.iter().map(|f| &f.file))
                .collect();
            let main = check_main(&module, &res, &checked);
            let errors: Vec<String> = res
                .diagnostics
                .iter()
                .chain(&checked.diagnostics)
                .chain(&main)
                .map(|d| d.render_files(&files))
                .collect();
            assert!(errors.is_empty(), "{}", errors.join("\n"));
            // Every type is known, except in generic functions (T33).
            for (span, ty) in &checked.expr_types {
                let mut vars = Vec::new();
                collect_vars(ty, &mut vars);
                let left = vars.iter().find(|v| !checked.generic.contains(v));
                assert!(
                    left.is_none(),
                    "{}: a type variable is left at {:?} in `{}`",
                    path.display(),
                    span,
                    file.slice(*span)
                );
            }
        }
    }
}

#[test]
fn let_polymorphism() {
    insta::assert_snapshot!(dump(
        "let id = x => x\n\
         let a = id(1)\n\
         let b = id(\"one\")\n\
         let pair = (x, y) => (x, y)\n\
         let p = pair(true, id('c'))\n\
         let none = None\n\
         let n1: option<int> = none\n\
         let n2: option<string> = none\n\
         let empty = []\n\
         let xs: array<int> = empty\n\
         let ys: array<bool> = empty\n\
         let wrapped = Some(x => x)\n\
         let local = () => {\n  let id = x => x\n  (id(1), id(\"one\"))\n}\n\
         let rec len = xs => if true { 0 } else { len(xs) + 1 }\n\
         let lens = (len([1]), len([\"a\"]))\n"
    ));
}

#[test]
fn value_restriction() {
    insta::assert_snapshot!(dump(
        "let id = x => x\n\
         let applied = id(None)\n\
         let a: option<int> = applied\n\
         let b: option<string> = applied\n\
         let captured = y => {\n  let k = z => y\n  (k(1), k(\"a\"))\n}\n\
         let mutable = () => {\n  let mut f = x => x\n  let one = f(1)\n  f(\"one\")\n}\n"
    ));
}

#[test]
fn annotation_variables_are_rigid() {
    insta::assert_snapshot!(dump(
        "let pick = (a: 'a, b: 'a): 'a => if true { a } else { b }\n\
         let first = (xs: array<'a>): option<'a> => None\n\
         let x = first([1])\n\
         let y = first([\"s\"])\n\
         let konst = (x: 'b, y) => x\n\
         let nested = (x: 'a) => {\n  let inner = (y: 'a) => y\n  inner(x)\n}\n\
         let toInt = (x: 'a): int => x\n\
         let swap = (x: 'a, y: 'b): 'a => y\n\
         let inc = (x: 'a) => x + 1\n\
         let five: 'a = 5\n\
         let computed: array<'a> = panic(\"no\")\n\
         let local = (n: int) => {\n  let mut s: array<'a> = []\n  s->Array.length + n\n}\n\
         let around = (x: 'a): array<'a> => {\n  let mut s: array<'a> = []\n  s->Array.push(x)\n  s\n}\n"
    ));
}

#[test]
fn where_clauses() {
    insta::assert_snapshot!(dump(
        "let max = (a: 'a, b: 'a): 'a where 'a: Ord => a\n\
         let describe = (x: 'a): string where 'a: Show => \"x\"\n\
         let both = (k: 'k, v: 'v): 'v where 'k: Eq, 'v: Num => v\n\
         let unused = (a: 'a): 'a where 'b: Ord => a\n\
         let typo = (a: 'a): 'a where 'a: Ordd => a\n\
         let unknown = (a: 'a): 'a where 'a: Display => a\n"
    ));
}

#[test]
fn operators_infer_trait_bounds() {
    insta::assert_snapshot!(dump(
        "let add = (a, b) => a + b\n\
         let three = add(1, 2)\n\
         let half = add(0.5, 0.25)\n\
         let same = (a, b) => a == b\n\
         let less = (a, b) => a < b\n\
         let both = (a, b) => a < b && a != b\n\
         let neg = x => -x\n\
         let describe = x => `value: ${x}`\n\
         let wrapInt = (a: int, b) => a *% b\n\
         let maxOf = (a: 'a, b: 'a): 'a where 'a: Ord => if a > b { a } else { b }\n\
         let m = maxOf(\"a\", \"b\")\n\
         let arrays = [1, 2] == [3]\n\
         let tuples = (1, \"a\") < (2, \"b\")\n\
         let nested = [Some(1.5)] <= [None]\n\
         let shown = `${(1, [true])} ${describe}`\n"
    ));
}

#[test]
fn operator_trait_errors() {
    insta::assert_snapshot!(dump(
        "let s = \"a\" + \"b\"\n\
         let b = true * false\n\
         let f = (x: int) => x\n\
         let g = f == f\n\
         let h = [Some(f)] < []\n\
         let w = 1.5 +% 2.0\n\
         let u = -\"x\"\n\
         let c = \"a\" < 1\n\
         let add = (a, b) => a + b\n\
         let e = add(\"x\", \"y\")\n\
         let maxOf = (a: 'a, b: 'a): 'a where 'a: Ord => a\n\
         let k = maxOf(f, f)\n"
    ));
}

#[test]
fn annotation_variables_need_where() {
    insta::assert_snapshot!(dump(
        "let less = (a: 'a, b: 'a) => a < b\n\
         let same = (a: 'a) => a == a\n\
         let show = (a: 'a): string => `${a}`\n\
         let wrap = (a: 'a, b: 'a): 'a where 'a: Num => a +% b\n\
         let ordIsEq = (a: 'a, b: 'a) where 'a: Ord => a == b\n\
         let sum = (a: 'n, b: 'n): 'n where 'n: Num => a + b - a * b\n"
    ));
}

#[test]
fn leftover_variables() {
    insta::assert_snapshot!(dump(
        "let id = x => x\n\
         let compared = id(x => x == x)\n\
         let empty = id([])\n\
         let local = () => {\n  let xs = id([])\n  xs == xs\n}\n\
         let added = id(x => x + x)\n\
         let wrap = (a, b) => a +% b\n\
         let add = (a, b) => a + b\n\
         let shown = `${add}`\n"
    ));
}

#[test]
fn primitive_types() {
    insta::assert_snapshot!(dump(
        "let a = 127i8\nlet b = -128i8\nlet c = 255u8\nlet d = 0xffu8\nlet e = -9223372036854775808\n\
         let f = 9223372036854775807\nlet g = 340282366920938463463374607431768211455u128\n\
         let h = -170141183460469231731687303715884105728i128\nlet i = 0b1111_1111u8\n\
         let j = 1_000_000\nlet k = 3.4e38f32\nlet l = 1.7976931348623157e308\nlet m = -0u8\n\
         let n = 'x'\nlet o = \"text\"\nlet p = ()\nlet q = false\n"
    ));
}

#[test]
fn literal_ranges() {
    insta::assert_snapshot!(dump(
        "let a = 128i8\nlet b = -129i8\nlet c = 256u8\nlet d = -1u32\nlet e = 9223372036854775808\n\
         let f = 0x1_0000u16\nlet g = 999999999999999999999999999999999999999999\n\
         let h = 1e39f32\nlet i = 1e309\nlet j = -300u8\n"
    ));
}

#[test]
fn numbers_never_convert() {
    insta::assert_snapshot!(dump(
        "let a: i32 = 7\nlet b: float = 2\nlet c: f32 = 1.5\nlet d: int = 3.0\nlet e: u8 = -1i32\n\
         let n = 10\nlet f: float = n\nlet x = 2.5\nlet g = x * 2\nlet h: int = x\n\
         let i = n + 0x10i64\nlet j: float = 1e3f32\nlet k: int = 1.5\n"
    ));
}

#[test]
fn literal_suggestions_fit() {
    insta::assert_snapshot!(dump("let a: i8 = 300\nlet b: u8 = -1\nlet c: f32 = 1e39\n"));
}

#[test]
fn type_declarations() {
    insta::assert_snapshot!(dump(
        "type point = {x: float, y: float}\n\
         type user = {id: int, mut name: string, age?: int}\n\
         type shape = Circle({radius: float}) | Square(float) | Empty\n\
         type rec tree<'a> = Leaf | Node(tree<'a>, 'a, tree<'a>)\n\
         type pair<'a, 'b> = ('a, 'b)\n\
         type id = int\n\
         type rec expr = Num(int) | Add(exprs)\nand exprs = array<expr>\n\
         let p: pair<int, string> = (1, \"a\")\n\
         let i: id = 5\n\
         let n: int = i\n\
         let circle = Circle\n\
         let square = Square(2.0)\n\
         let empty = Empty\n\
         let tree = Node(Leaf, 1, Leaf)\n\
         let leaf = Leaf\n\
         let sum = Add([Num(1), Num(2)])\n\
         let xs: exprs = [sum]\n\
         let getX = (q: point) => q.x\n\
         let age = (u: user) => u.age\n\
         let name = u => u.name\n\
         let area = p => p.x * p.y\n\
         let radius = r => r.radius\n"
    ));
}

#[test]
fn type_declaration_errors() {
    insta::assert_snapshot!(dump(
        "type point = {x: float, y: float}\n\
         type size = {x: float, h: float}\n\
         type box<'a> = {item: 'a}\n\
         type shape = Square(float) | Empty\n\
         type rec loop = array<loop>\n\
         type rec a = (b, int)\nand b = option<a>\n\
         type dup = {f: int, f: string}\n\
         let p = (b: box) => b\n\
         let q = (b: box<int, int>) => b\n\
         let r = v => v.x\n\
         let s = v => v.itme\n\
         let t = (v: point) => v.z\n\
         let u = (v: point) => v.yy\n\
         let w = (n: int) => n.x\n\
         let g = Square(1.0, 2.0)\n\
         let h = Empty(1)\n\
         let k: box<int> = Square(1.0)\n"
    ));
}

#[test]
fn record_literals() {
    insta::assert_snapshot!(dump(
        "type user = {id: int, mut name: string, mut tags: array<string>, age?: int}\n\
         type point = {x: float, y: float}\n\
         type t = {id: int, title: string, done: bool}\n\
         type create = {title: string}\n\
         type patch = {title?: string, done?: bool}\n\
         type box<'a> = {item: 'a}\n\
         type shape = Circle({radius: float}) | Square(float)\n\
         let ada = {id: 1, name: \"Ada\", tags: []}\n\
         let linus = {id: 2, name: \"Linus\", tags: [], age: 54}\n\
         let maybe = (a: option<int>) => {id: 3, name: \"M\", tags: [], age: ?a}\n\
         let name = \"Grace\"\n\
         let grace = {id: 4, name, tags: [\"x\"]}\n\
         let copy = {...ada, id: 99}\n\
         let todo = {id: 1, title: \"a\", done: false}\n\
         let c: create = {title: \"x\"}\n\
         let p: patch = {title: \"x\"}\n\
         let b = {item: 5}\n\
         let circle = Circle({radius: 1.0})\n\
         let moved = (p: point) => {...p, x: p.x + 1.0}\n\
         let make = (): point => {x: 1.0, y: 2.0}\n\
         let picked: patch = if true { {done: true} } else { {title: \"y\"} }\n\
         let apply = (f: patch => bool) => f({done: false})\n\
         let viaHint = apply(q => q.done == Some(true))\n\
         let ages = [linus, {...ada, age: ?None}]\n"
    ));
}

#[test]
fn record_literal_errors() {
    insta::assert_snapshot!(dump(
        "type user = {id: int, name: string, age?: int}\n\
         type create = {title: string}\n\
         type patch = {title?: string, done?: bool}\n\
         type point = {x: float, y: float}\n\
         let a = {id: 1}\n\
         let b = {id: 1, name: \"a\", nmae: \"b\"}\n\
         let c = {id: 1, name: \"a\", name: \"b\"}\n\
         let d = {id: \"1\", name: \"a\"}\n\
         let e = {id: 1, name: \"a\", age: ?5}\n\
         let f = {id: 1, name: ?\"a\"}\n\
         let g = {title: \"x\"}\n\
         let h = {zzz: 1}\n\
         let i = {x: 1.0}\n\
         let base: user = {id: 1, name: \"a\"}\n\
         let j = {...base, idd: 2}\n\
         let k = (p: point) => {...p, x: 1}\n\
         let l: point = {id: 1, name: \"a\"}\n"
    ));
}

#[test]
fn patterns_and_switch() {
    insta::assert_snapshot!(dump(
        "type shape = Circle({radius: float}) | Square(float) | Empty\n\
         type point = {x: float, y: float}\n\
         type rec tree<'a> = Leaf | Node(tree<'a>, 'a, tree<'a>)\n\
         let area = (s: shape) => switch s {\n  | Circle({radius}) => radius * radius\n  | Square(w) => w * w\n  | Empty => 0.0\n  }\n\
         let name = n => switch n { | 0 => \"zero\" | 1 | 2 => \"few\" | 3..9 => \"some\" | _ => \"many\" }\n\
         let first = xs => switch xs { | [] => None | [x, ...rest] => Some((x, rest)) }\n\
         let rec size = t => switch t { | Leaf => 0 | Node(l, _, r) => size(l) + 1 + size(r) }\n\
         let isOrigin = p => switch p { | {x: 0.0, y: 0.0} => true | _ => false }\n\
         let both = pair => switch pair { | (true, true) => 1 | (false, _) | (_, false) => 0 }\n\
         let positive = o => switch o { | Some(n) if n > 0 => n | Some(_) => 0 | None => -1 }\n\
         let message = r => switch r { | Ok() => \"ok\" | Error(e) => e }\n\
         let kind = c => switch c { | 'a'..'z' => \"lower\" | 'A'..'Z' => \"upper\" | _ => \"other\" }\n\
         let byte = (b: u8) => switch b { | 0u8..127u8 => \"ascii\" | 128u8..255u8 => \"high\" }\n\
         let whole = o => switch o { | Some(_) as all => all | None => None }\n\
         let either = r => switch r { | Ok(x) | Error(x) => x }\n\
         let pairs = xs => switch xs { | [] | [_] => 0 | [a, b, ...rest] => a + b }\n\
         let (a, b) = (1, \"x\")\n\
         let {x, y} = {x: 1.0, y: 2.0}\n\
         let unwrap = (o: option<int>) => {\n  let Some(v) = o else { panic(\"none\") }\n  v\n}\n"
    ));
}

#[test]
fn pattern_errors() {
    insta::assert_snapshot!(dump(
        "type shape = Circle({radius: float}) | Square(float) | Empty\n\
         type color = Red | Green | Blue\n\
         let a = (s: shape) => switch s { | Circle(_) => 1 }\n\
         let b = (c: color) => switch c { | Red => 1 | Green => 2 | Red => 3 | Blue => 4 }\n\
         let c = (n: int) => switch n { | 0 => \"a\" | 1 => \"b\" }\n\
         let d = (o: option<int>) => switch o { | Some(n) if n > 0 => n | None => 0 }\n\
         let e = (xs: array<int>) => switch xs { | [] => 0 | [_] => 1 }\n\
         let f = (p: (bool, bool)) => switch p { | (true, _) => 1 | (_, true) => 2 }\n\
         let g = (s: string) => switch s { | \"a\" => 1 }\n\
         let h = (s: shape) => switch s { | Square => 1 | _ => 0 }\n\
         let i = (s: shape) => switch s { | Empty(x) => 1 | _ => 0 }\n\
         let j = (c: color) => switch c { | \"red\" => 1 | _ => 0 }\n\
         let k = (n: int) => switch n { | 9..1 => 1 | _ => 0 }\n\
         let m = (o: option<int>) => {\n  let Some(v) = o\n  v\n}\n\
         let n = (x: int) => {\n  let y = x else { panic(\"x\") }\n  y\n}\n\
         let o = (Some(v)) => v\n\
         let p = (r: result<int, string>) => switch r { | Ok(x) | Error(x) => 0 }\n\
         let q = (n: int) => switch n { | 300u8 => 1 | _ => 0 }\n\
         let r = (n: int) => switch n { | _ => 1 | 0 => 2 }\n\
         let s = (c: color) => switch c { | Red => 1 | _ => 2 }\n\
         let t = (b: u8) => switch b { | 0u8..100u8 => 1 | 200u8..255u8 => 2 }\n\
         let u = (s: shape) => switch s { | Square(1.0) => 1 | Circle(_) | Empty => 0 }\n"
    ));
}

#[test]
fn exhaustiveness_details() {
    insta::assert_snapshot!(dump(
        "type flags = {on: bool, level: int}\n\
         let a = (c: char) => switch c { | 'a'..'z' => 1 }\n\
         let b = (x: (option<bool>, int)) => switch x { | (Some(true), _) => 1 | (None, 0) => 2 }\n\
         let c = (n: i8) => switch n { | -128i8..-1i8 => 1 | 1i8..127i8 => 2 }\n\
         let d = (u: u128) => switch u { | 0u128 => 1 | 1u128..340282366920938463463374607431768211455u128 => 2 }\n\
         let e = (b: bool) => switch b { | true => 1 | false => 0 | _ => 2 }\n\
         let f = (xs: array<int>) => switch xs { | [_, ...rest] => 1 | [] => 0 }\n\
         let g = (o: option<option<int>>) => switch o { | Some(Some(_)) => 1 | None => 0 }\n\
         let h = (f: flags) => switch f { | {on: true} => 1 }\n\
         let i = (c: char) => switch c { | 'a' | 'b' => 1 | 'a'..'c' => 2 | _ => 3 }\n\
         let j = (x: float) => switch x { | 0.0 => 1 | -0.0 => 2 | _ => 3 }\n"
    ));
}

#[test]
fn mutation() {
    insta::assert_snapshot!(dump(
        "type user = {id: int, mut name: string, mut tags: array<string>}\n\
         type counter = {name: string, mut hits: int}\n\
         let count = (xs: array<int>) => {\n  let mut total = 0\n  total = total + 1\n  total\n}\n\
         let rename = (u: user) => {\n  let mut u = u\n  u.name = \"Ada L.\"\n  u.tags[0] = \"admin\"\n  u\n}\n\
         let bump = (mut c: counter) => {\n  c.hits = c.hits + 1\n  c\n}\n\
         let edit = (xs: array<int>) => {\n  let mut ys = xs\n  ys[0] = 99\n  let ys = ys\n  ys\n}\n\
         let grid = () => {\n  let mut g = [[0, 1], [2, 3]]\n  g[1][0] = 5\n  g\n}\n"
    ));
}

#[test]
fn mutation_errors() {
    insta::assert_snapshot!(dump(
        "type user = {id: int, mut name: string}\n\
         type wrapper = {inner: user, mut other: user}\n\
         let a = () => {\n  let total = 0\n  total = 1\n}\n\
         let b = (n: int) => {\n  n = 2\n}\n\
         let c = (u: user) => {\n  let mut u = u\n  u.id = 99\n}\n\
         let d = (u: user) => {\n  u.name = \"x\"\n}\n\
         let e = (xs: array<int>) => {\n  xs[0] = 1\n}\n\
         let f = (w: wrapper) => {\n  let mut w = w\n  w.inner.name = \"x\"\n  w.other.name = \"y\"\n}\n\
         let g = (o: option<int>) => switch o {\n  | Some(n) => {\n    n = 1\n  }\n  | None => ()\n  }\n\
         let h = () => {\n  let mut x = 1\n  let x = x\n  x = 2\n}\n\
         let k = () => {\n  let mut s = \"a\"\n  s = 1\n}\n"
    ));
}

#[test]
fn divergence_and_loops() {
    insta::assert_snapshot!(dump(
        "let firstPositive = (xs: array<int>): option<int> => {\n  for x in xs {\n    if x > 0 { return Some(x) }\n  }\n  None\n}\n\
         let early = n => {\n  if n < 0 { return \"negative\" }\n  \"other\"\n}\n\
         let nothing = () => {\n  return\n}\n\
         let count = () => {\n  let mut total = 0\n  for i in 0 to 9 { total = total + i }\n  for i in 9u8 downto 0u8 { if i == 5u8 { break } }\n  total\n}\n\
         let loop = () => {\n  let mut i = 0\n  while i < 10 {\n    i = i + 1\n    if i == 3 { continue }\n  }\n  i\n}\n\
         let pairs = xs => {\n  let mut sum = 0\n  for (a, b) in xs { sum = sum + a * b }\n  sum\n}\n\
         let unwrap = (o: option<int>): int => {\n  let Some(v) = o else { return 0 }\n  v\n}\n\
         let orPanic = (o: option<string>) => {\n  let Some(v) = o else {\n    Console.log(\"missing\")\n    panic(\"no value\")\n  }\n  v\n}\n\
         let branches = (o: option<int>) => {\n  let Some(v) = o else {\n    if true { return 1 } else { panic(\"x\") }\n  }\n  v\n}\n\
         let anyType = (b: bool): string => if b { \"yes\" } else { panic(\"no\") }\n\
         let inner = (xs: array<int>) => xs->Array.forEach(x => {\n  if x > 1 { return () }\n})\n"
    ));
}

#[test]
fn divergence_errors() {
    insta::assert_snapshot!(dump(
        "let a = return 1\n\
         let b = (n: int): string => {\n  if n > 0 { return 1 }\n  \"x\"\n}\n\
         let c = n => {\n  if n { return 1 }\n  \"x\"\n}\n\
         let d = () => {\n  break\n}\n\
         let e = (xs: array<int>) => {\n  for x in xs {\n    let f = () => { continue }\n  }\n}\n\
         let g = (o: option<int>) => {\n  let Some(v) = o else { Console.log(\"no\") }\n  v\n}\n\
         let h = () => {\n  for x in 1.0 to 2.0 { () }\n}\n\
         let i = () => {\n  for x in \"abc\" { () }\n}\n\
         let j = (xs: array<option<int>>) => {\n  for Some(x) in xs { () }\n}\n\
         let k = () => {\n  for i in 0 to 9u8 { () }\n}\n\
         let l = (o: option<int>) => {\n  let Some(v) = o else {\n    if true { return 1 }\n  }\n  v\n}\n\
         let m = try Some(1)\n\
         let n = (): int => {\n  return\n}\n"
    ));
}

#[test]
fn try_gives_or_returns() {
    insta::assert_snapshot!(dump(
        "type dbError = NotFound(int) | Timeout\n\
         type configError = Missing(string)\n\
         @deriving(From)\ntype appError = Database(dbError) | Config(configError) | Other\n\
         let load = (id: int): result<string, dbError> =>\n  if id > 0 { Ok(\"ada\") } else { Error(NotFound(id)) }\n\
         let config = (): result<int, configError> => Ok(1)\n\
         let start = (): result<unit, appError> => {\n  let id = try config()\n  let name = try load(id)\n  Ok()\n}\n\
         let same = (): result<string, dbError> => {\n  let name = try load(1)\n  Ok(name)\n}\n\
         let inferred = () => {\n  let name = try load(1)\n  Ok(name)\n}\n\
         let inner = (f: () => result<int, dbError>) => () => {\n  let n = try f()\n  Ok(n + 1)\n}\n\
         let dropped = () => {\n  let _ = load(1)\n  ()\n}\n\
         let generic = (r: result<int, 'e>): result<int, 'e> => {\n  let n = try r\n  Ok(n)\n}\n"
    ));
}

#[test]
fn try_errors() {
    insta::assert_snapshot!(dump(
        "type dbError = NotFound(int)\n\
         type netError = Down\n\
         @deriving(From)\ntype appError = Database(dbError)\n\
         type plain = Plain(dbError)\n\
         @deriving(From)\ntype dup = A(dbError) | B(dbError)\n\
         let load = (): result<int, dbError> => Ok(1)\n\
         let net = (): result<int, netError> => Ok(1)\n\
         let a = (o: option<int>): result<int, string> => {\n  let v = try o\n  Ok(v)\n}\n\
         let b = (): int => {\n  let v = try load()\n  v\n}\n\
         let c = (): result<int, appError> => {\n  let v = try net()\n  Ok(v)\n}\n\
         let d = (): result<int, plain> => {\n  let v = try load()\n  Ok(v)\n}\n\
         let e = (): result<int, string> => {\n  let v = try load()\n  Ok(v)\n}\n\
         let f = (n: int): result<int, string> => {\n  let v = try n\n  Ok(v)\n}\n\
         let g = () => {\n  load()\n  ()\n}\n\
         let h = (xs: array<int>) => {\n  for x in xs { load() }\n}\n"
    ));
}

/// For each top-level function, whether each parameter keeps a closure
/// passed to it (§5), then every error, rendered.
fn keeps(text: &str) -> String {
    let file = SourceFile::new("test.hex", text);
    let parsed = parse(&file);
    if let Some(d) = parsed.diagnostics.first() {
        panic!("parse error:\n{}", d.render(&file));
    }
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    let mut out = String::new();
    for item in &parsed.module.items {
        let bindings: Vec<_> = match &item.kind {
            ItemKind::Let(binding) => match &binding.pattern.kind {
                PatternKind::Var(name) => vec![(name, &binding.value)],
                _ => Vec::new(),
            },
            ItemKind::LetRec(bindings) => bindings.iter().map(|b| (&b.name, &b.value)).collect(),
            _ => Vec::new(),
        };
        for (name, value) in bindings {
            let ExprKind::Function(function) = &value.kind else {
                continue;
            };
            let Some(flags) = checked.keeps.get(&res.bindings[&name.span]) else {
                continue;
            };
            let params: Vec<String> = function
                .params
                .iter()
                .map(|param| match &param.kind {
                    ParamKind::Positional { pattern, .. } => match &pattern.kind {
                        PatternKind::Var(name) => name.text.clone(),
                        _ => "_".to_string(),
                    },
                    ParamKind::Labeled { label, .. } => format!("~{}", label.text),
                })
                .zip(flags)
                .map(|(param, kept)| format!("{param}: {}", if *kept { "kept" } else { "here" }))
                .collect();
            out.push_str(&format!("{}({})\n", name.text, params.join(", ")));
        }
    }
    let files: Vec<&SourceFile> = std::iter::once(&file)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    for diagnostic in res.diagnostics.iter().chain(&checked.diagnostics) {
        out.push('\n');
        out.push_str(&diagnostic.render_files(&files));
    }
    out
}

#[test]
fn closure_parameters() {
    insta::assert_snapshot!(keeps(
        "let each = (xs: array<int>, f) => xs->Array.forEach(f)\n\
         let store = f => [f]\n\
         let ret = f => f\n\
         let later = f => () => f()\n\
         let now = f => {\n  f()\n  f()\n}\n\
         let wrapped = f => [1, 2]->Array.forEach(x => f(x))\n\
         let deferred = f => {\n  let g = () => f()\n  g\n}\n\
         let pass = f => store(f)\n\
         let passHere = f => now(f)\n\
         let rec repeat = (f, n) => if n > 0 {\n  f()\n  repeat(f, n - 1)\n}\n\
         let rec ping = (f, n) => if n > 0 { pong(f, n - 1) }\n\
         and pong = (f, n) => ping(f, n)\n\
         let rec a = f => b(f)\n\
         and b = f => [f]\n\
         let serve = (router, f) => router->Http.get(\"/\", f)\n\
         let spawn = (s, f) => s->Task.spawn(f)\n\
         let both = (f, g) => Task.both(f, g)\n\
         let indirect = (h, f) => h(f)\n\
         let partial = f => store(f, ...)\n\
         let other = f => Toml.parse(f)\n"
    ));
}

#[test]
fn closures_the_stdlib_keeps_or_runs_while_it_changes_a_variable() {
    // §5: a closure may change a `let mut` variable only when it runs on
    // the spot. A stdlib parameter that is not typed as a function takes
    // the closure as a value (`Array.push`, `Map.set`, `Channel.send`,
    // `Shared.make`), so that closure is kept, and so is a parameter a
    // function of the program hands to one. And while `Array.sort` works
    // on a variable, its comparator cannot change that variable.
    // `Sql.Pool.make` keeps the function that opens a connection, and
    // `Net.serve` runs its handler on a task for each connection. What
    // stays allowed is at the end.
    insta::assert_snapshot!(dump(
        r#"let pushed = () => {
  let mut n = 0
  let mut fs = []
  fs->Array.push(() => { n = n + 1 })
  fs->Array.unshift(() => { n = n + 2 })
  fs
}

let mapped = () => {
  let mut n = 0
  let mut m = Map.make()
  m->Map.set("k", () => { n = n + 1 })
  m
}

let sent = () => {
  let mut n = 0
  let (tx, rx) = Channel.bounded(1)
  tx->Channel.send(() => { n = n + 1 })
  rx
}

let shared = () => {
  let mut n = 0
  Shared.make(() => { n = n + 1 })
}

let keep = f => {
  let mut fs = []
  fs->Array.push(f)
  fs
}

let throughMine = () => {
  let mut n = 0
  keep(() => { n = n + 1 })
}

let sorted = () => {
  let mut xs = [3, 1, 2]
  xs->Array.sort((a, b) => {
    xs->Array.push(0)
    compare(a, b)
  })
  xs->Array.sort((a, b) => {
    xs = []
    compare(a, b)
  })
  xs->Array.sort((a, b) => {
    [a]->Array.forEach(x => xs->Array.push(x))
    compare(a, b)
  })
  xs
}

type state = {mut items: array<int>, mut count: int}

let sortedField = () => {
  let mut st = {items: [2, 1], count: 0}
  st.items->Array.sort((a, b) => {
    st.count = st.count + 1
    compare(a, b)
  })
  st
}

let pooled = () => {
  let mut opened = 0
  Sql.Pool.make(~max=2, () => {
    opened = opened + 1
    Ok(opened)
  })
}

let served = () => {
  let mut hits = 0
  Net.serve(_ => {
    hits = hits + 1
    let done: result<unit, string> = Ok()
    done
  }, ~port=7000)
}

let allowed = () => {
  let mut total = 0
  let mut calls = 0
  let mut xs = [3, 1, 2]
  xs->Array.forEach(x => total = total + x)
  xs->Array.sort((a, b) => {
    calls = calls + 1
    compare(a + xs->Array.unsafeGet(0), b + xs->Array.unsafeGet(0))
  })
  xs->Array.forEach(x => xs->Array.push(x))
  let mut fs = []
  fs->Array.push(() => total)
  (total, calls, xs, fs)
}
"#
    ));
}

#[test]
fn an_item_seen_outside_its_file_names_no_private_type() {
    // §9 (R22): a `pub` or `pub(package)` function, value or type whose
    // type names a type that is seen less widely would hand that type's
    // fields to files that cannot name it. `pub opaque` hides what a type
    // is made of, a private item may use anything, and so may an item of a
    // private module. `main` is called by the runtime only.
    insta::assert_snapshot!(dump(
        r#"type hidden = {n: int}
pub(package) type inner = {m: int}
pub type shown = {k: int}

pub let leak = (): hidden => {n: 1}
pub let take = (h: hidden): int => h.n
pub let inferred = () => {n: 2}
pub let many = (): array<option<hidden>> => []
pub(package) let near = (): hidden => {n: 3}
pub let wide = (): inner => {m: 1}
pub type holder = {item: hidden}
pub type either = Left(hidden) | Right({value: inner})
pub type alias = array<hidden>

pub opaque type sealed = {item: hidden}
pub let seal = (): sealed => {item: {n: 4}}
pub let fine = (): shown => {k: 1}
pub(package) let alsoFine = (): inner => {m: 2}
let own = (): hidden => {n: 5}

module Private = {
  pub let make = (): hidden => {n: 6}
}

pub module Open = {
  pub let make = (): hidden => {n: 7}
}

type failure = Broken(string)
pub let main = (_args: array<string>): result<unit, failure> => Ok()
"#
    ));
}

#[test]
fn closures_changing_let_mut() {
    insta::assert_snapshot!(keeps(
        "let ok = (items: array<int>) => {\n  let mut total = 0\n  \
         items->Array.forEach(item => total = total + item)\n  \
         items->Array.forEach(x => items->Array.forEach(y => total = total + x * y))\n  \
         let f = () => {\n    let mut own = 0\n    own = own + 1\n    own\n  }\n  \
         let get = () => total + 1\n  total + f() + get()\n}\n\
         let byHttp = router => {\n  let mut total = 0\n  \
         router->Http.get(\"/hit\", _ => {\n    total = total + 1\n    Ok(Http.text(\"ok\"))\n  })\n}\n\
         let byTask = s => {\n  let mut n = 0\n  s->Task.spawn(() => n = n + 1)\n  n\n}\n\
         let register = f => [f]\n\
         let byUser = () => {\n  let mut n = 0\n  let _ = register(() => n = n + 1)\n  n\n}\n\
         let byParam = run => {\n  let mut n = 0\n  run(() => n = n + 1)\n  n\n}\n\
         let byLet = () => {\n  let mut n = 0\n  let inc = () => n = n + 1\n  inc()\n  n\n}\n\
         let byValue = () => {\n  let mut n = 0\n  let fs = [() => n = n + 1]\n  n\n}\n\
         let twice = (f, x) => {\n  f()\n  f()\n  x\n}\n\
         let byPartial = () => {\n  let mut n = 0\n  let g = twice(() => n = n + 1, ...)\n  n\n}\n\
         let nested = () => {\n  let mut n = 0\n  \
         let inc = () => [1]->Array.forEach(x => n = n + x)\n  n\n}\n\
         let places = () => {\n  let mut xs = [1, 2]\n  let f = () => {\n    xs[0] = 5\n    xs[1] = 6\n  }\n  xs\n}\n\
         let mutParam = (mut v: array<int>) => {\n  let keep = () => v[0] = 1\n  v\n}\n\
         let called = () => {\n  let mut n = 0\n  (() => n = n + 1)()\n  n\n}\n"
    ));
}

#[test]
fn task_closures_capture_no_let_mut() {
    // Reference §12: a task may capture immutable values, `Shared` values
    // and channels; `let mut` variables cannot cross. Reading one captures
    // its value (§4, §5), so only changing it is an error.
    insta::assert_snapshot!(keeps(
        "let reads = () => {\n  let mut n = 1\n  n = n + 1\n  Task.both(() => n + 1, () => n * 2)\n}\n\
         let shared = s => {\n  let hits = Shared.make(0)\n  \
         s->Task.spawn(() => {\n    let _ = hits->Shared.update(n => n + 1)\n  })\n}\n\
         let own = xs => Task.map(xs, x => {\n  let mut total = 0\n  \
         [x]->Array.forEach(y => total = total + y)\n  total\n})\n\
         let inScope = () => {\n  let mut n = 0\n  Task.scope(s => n = n + 1)\n  n\n}\n\
         let both = () => {\n  let mut n = 0\n  Task.both(() => n = n + 1, () => 2)\n}\n\
         let mapped = xs => {\n  let mut seen = 0\n  xs->Task.map(x => {\n    seen = seen + 1\n    x\n  })\n}\n\
         let timed = () => {\n  let mut n = 0\n  Task.timeout(~ms=100, () => n = n + 1)\n}\n\
         let isolated = () => {\n  let mut n = 0\n  Task.isolate(() => n = n + 1)\n}\n\
         let nested = (s, xs) => {\n  let mut total = 0\n  \
         s->Task.spawn(() => xs->Array.forEach(x => total = total + x))\n}\n\
         let pushed = s => {\n  let mut items = [1]\n  s->Task.spawn(() => items->Array.push(2))\n}\n\
         let param = (s, mut v: array<int>) => {\n  s->Task.spawn(() => v[0] = 1)\n  v\n}\n\
         let inBackground = (s, f) => s->Task.spawn(f)\n\
         let viaWrapper = s => {\n  let mut n = 0\n  inBackground(s, () => n = n + 1)\n  n\n}\n\
         let later = (s, f) => s->Task.spawn(() => f())\n\
         let viaCapture = s => {\n  let mut n = 0\n  later(s, () => n = n + 1)\n  n\n}\n"
    ));
}

#[test]
fn type_spread() {
    insta::assert_snapshot!(dump(
        "type user = {id: int, mut name: string, age?: int}\n\
         type admin = {...user, perms: array<string>}\n\
         type page<'a> = {items: array<'a>, total: int}\n\
         type next<'a> = {...page<'a>, next: int}\n\
         type stamped = {at: int, ...admin}\n\
         type rec a = {...b, x: int}\nand b = {y: int}\n\
         type event = Signup({...user, at: int}) | Quit\n\
         let ada: admin = {id: 1, name: \"Ada\", perms: []}\n\
         let rename = (a: admin) => {\n  let mut a = a\n  a.name = \"Grace\"\n  a\n}\n\
         let n: next<string> = {items: [\"x\"], total: 1, next: 2}\n\
         let s = {at: 3, id: 1, name: \"Ada\", perms: [\"root\"]}\n\
         let both = {x: 1, y: 2}\n\
         let e = Signup({id: 1, name: \"Ada\", at: 0})\n\
         let notUser: user = ada\n\
         let plain = {id: 1, name: \"Ada\"}\n\
         let unclear = r => r.perms\n"
    ));
}

#[test]
fn type_spread_errors() {
    insta::assert_snapshot!(dump(
        "type user = {id: int, name: string}\n\
         type shape = Circle(float) | Square(float)\n\
         type pair = (int, int)\n\
         type a = {...user, id: string}\n\
         type b = {name: string, ...user}\n\
         type c = {...user, ...user}\n\
         type d = {...shape}\n\
         type e = {...pair}\n\
         type f<'x> = {...'x}\n\
         type g = {...user<int>}\n\
         type h = {...h, x: int}\n\
         type rec i = {...j}\nand j = {...k, y: int}\nand k = {...i}\n\
         type rec l = {...l}\n"
    ));
}

#[test]
fn type_spread_copies_field_details() {
    let file = SourceFile::new(
        "test.hex",
        "type user = {mut id: int, @Json.key(\"full_name\") name?: string}\n\
         type admin = {...user, perms: array<string>}\n",
    );
    let parsed = parse(&file);
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    // Without `@deriving(Json)` the attribute is an error, but it is still
    // copied.
    assert!(checked
        .diagnostics
        .iter()
        .all(|d| d.message == "`@Json.key` belongs to no derive here"));
    let admin = checked
        .types
        .values()
        .find(|decl| decl.name == "admin")
        .unwrap();
    let hex_types::DeclBody::Record(fields) = &admin.body else {
        panic!("admin is a record");
    };
    let summary: Vec<(&str, bool, bool, usize)> = fields
        .iter()
        .map(|f| (f.name.as_str(), f.mutable, f.optional, f.attributes.len()))
        .collect();
    assert_eq!(
        summary,
        [
            ("id", true, false, 0),
            ("name", false, true, 1),
            ("perms", false, false, 0)
        ]
    );
}

#[test]
fn labeled_arguments() {
    insta::assert_snapshot!(dump(
        "let greet = (~name, ~greeting=\"Hello\") => `${greeting}, ${name}`\n\
         let a = greet(~name=\"Ada\")\n\
         let b = greet(~greeting=\"Hi\", ~name=\"Grace\")\n\
         let dial = (~host: string, ~port: option<int>=?) => switch port {\n| Some(p) => p\n| None => 443\n}\n\
         let c = dial(~host=\"x\")\n\
         let d = dial(~port=80, ~host=\"x\")\n\
         let layout = (~title: string, children: array<string>) => (title, children)\n\
         let e = layout(~title=\"T\", [\"a\"])\n\
         let f = layout([\"a\"], ~title=\"T\")\n\
         let g = [\"a\"]->layout(~title=\"T\")\n\
         let name = \"Ada\"\n\
         let h = greet(~name)\n\
         let sum = (~x, ~y) => x + y\n\
         let i = sum(~y=1, ~x=2)\n\
         let callX = f => f(~x=1)\n\
         let j = callX((~x) => x * 2)\n\
         let k = callX(sum(~y=3, ...))\n"
    ));
}

#[test]
fn partial_application_and_placeholders() {
    insta::assert_snapshot!(dump(
        "let add = (a, b) => a + b\n\
         let add10 = add(10, ...)\n\
         let a = add10(5)\n\
         let greet = (~name: string, ~greeting=\"Hello\") => `${greeting}, ${name}`\n\
         let later = greet(...)\n\
         let named = greet(~name=\"Ada\", ...)\n\
         let b = named(~greeting=\"Hi\")\n\
         let tag = (x: int, label: string) => (x, label)\n\
         let apply = (f: int => (int, string)) => f(1)\n\
         let c = apply(tag(_, \"t\"))\n\
         let d = \"t\"->tag(1, _)\n\
         let thunk = add(1, 2, ...)\n\
         let e = thunk()\n"
    ));
}

#[test]
fn recursion_with_optional_labels() {
    // The recursive call is checked before the function's own parameters,
    // which already say that `~acc` is optional.
    insta::assert_snapshot!(dump(
        "let rec count = (~from: int, ~acc=0) => if from == 0 { acc } else { count(~from=from - 1) }\n\
         let rec walk = (n, ~seen: option<int>=?) => switch seen {\n| Some(_) => n\n| None => walk(n, ~seen=n)\n}\n"
    ));
}

#[test]
fn labeled_argument_errors() {
    insta::assert_snapshot!(dump(
        "let greet = (~name: string, ~greeting=\"Hello\") => `${greeting}, ${name}`\n\
         let add = (a: int, b: int) => a + b\n\
         let layout = (~title: string, children: array<string>) => title\n\
         let dial = (~host: string, ~port: option<int>=?) => host\n\
         let a = greet(~nmae=\"x\")\n\
         let b = greet()\n\
         let c = greet(~name=\"a\", ~name=\"b\")\n\
         let d = add(~a=1, 2)\n\
         let e = layout(\"t\", [\"a\"])\n\
         let f = add(_, _)\n\
         let g = add(_, ...)\n\
         let h = x => x(1, ...)\n\
         let i = dial(~host=\"x\", ~port=Some(80))\n\
         let j = (~port: int=?) => port\n\
         let k = (~n: int=\"x\") => n\n\
         let l = add(1)\n\
         let callX = (f) => f(~x=1)\n\
         let m = callX((~y) => y)\n"
    ));
}

#[test]
fn closures_passed_by_label() {
    insta::assert_snapshot!(keeps(
        "let onEvent = (~handler: () => unit) => [handler]\n\
         let each = (xs: array<int>, ~f: int => unit) => xs->Array.forEach(f)\n\
         let count = (xs: array<int>) => {\n  let mut n = 0\n  \
         xs->each(~f=x => n = n + x)\n  \
         let _ = onEvent(~handler=() => n = 0)\n  n\n}\n"
    ));
}

#[test]
fn hash_map_signatures() {
    insta::assert_snapshot!(dump(
        "let m = Map.fromEntries([(1, \"a\")])\n\
         let got = m->Map.get(1)\n\
         let keys = m->Map.keys\n\
         let fill = () => {\n  \
         let mut map = Map.make()\n  \
         map->Map.set(1, \"a\")\n  \
         map\n}\n\
         let set = Set.fromArray([1, 1, 2])\n\
         let has = set->Set.has(1)\n\
         let pairs = Map.fromEntries([(2, \"b\"), (1, \"a\")])->Map.entries\n\
         let both = Set.fromArray([1])->Set.union(Set.fromArray([2]))\n\
         let seen = (m: Map.t<int, string>) => m->Map.forEach((value, key) => Console.log(`${key}${value}`))\n\
         let h = hash((1, \"a\"))\n\
         let put = (mut map: Map.t<'k, 'v>, key: 'k, value: 'v): unit where 'k: Hash, 'k: Eq => {\n  \
         map->Map.set(key, value)\n}\n"
    ));
}

#[test]
fn hash_map_errors() {
    insta::assert_snapshot!(dump(
        "let fixed = Map.fromEntries([(1, \"a\")])\n\
         let rejected = () => fixed->Map.set(2, \"b\")\n\
         let hashed = (f: int => int) => Map.fromEntries([(f, 1)])\n\
         let missing = Map.lenght\n\
         let old = HashMap.make()\n\
         let gone = List.empty\n\
         let sized = Map.length\n\
         let listed = Set.toArray\n"
    ));
}

#[test]
fn json_signatures_and_errors() {
    insta::assert_snapshot!(dump(
        "let parsed = Json.parse(\"[1]\")\n\
         let text = Json.print(Json.null)\n\
         let todo = Json.object([(\"id\", Json.int(1)), (\"done\", Json.bool(true))])\n\
         let list = Json.array([1.5], Json.float)\n\
         let named = Json.string(\"a\")\n\
         let message = (e: Json.decodeError) => `${e}`\n\
         let same = parsed == Json.parse(\"[1]\")\n\
         let wrong = Json.array([1], Json.string)\n\
         let hidden = Json.Null\n\
         let inner = (j: Json.t) => switch j { | Json.Integer(n) => n | _ => 0 }\n\
         let private = Json.printNode\n"
    ));
}

#[test]
fn json_deriving_signatures() {
    insta::assert_snapshot!(dump(
        "@deriving(Json)\ntype t = {id: int, title: string}\n\
         @deriving(Json)\ntype patch = {title?: string}\n\
         @deriving(Json)\ntype rec tree = Leaf | Node(tree, int, tree)\n\
         let write = (v: t) => Json.toJson(v)\n\
         let read = (j: Json.t): result<t, Json.decodeError> => Json.fromJson(j)\n\
         let patched: result<patch, Json.decodeError> = Json.fromJson(Json.null)\n\
         let all = (xs: array<t>) => Json.toJson(xs)\n\
         let leaf = Json.toJson(Leaf)\n"
    ));
}

#[test]
fn json_named_functions_are_gone() {
    // D329 (T413): `@deriving(Json)` writes no functions by name; the old
    // spelling is an error that names `Json.toJson` or `Json.fromJson`.
    insta::assert_snapshot!(dump(
        "@deriving(Json)\ntype t = {id: int}\n\
         @deriving(Json)\ntype user = {name: string}\n\
         module Todo = {\n  @deriving(Json)\n  pub type t = {title: string}\n}\n\
         let a = toJson({id: 1})\n\
         let b = fromJson(Json.null)\n\
         let c = userToJson({name: \"Ada\"})\n\
         let d = userFromJson(Json.null)\n\
         let e = Todo.toJson\n\
         let f = Todo.createFromJson\n"
    ));
}

#[test]
fn json_codecs_of_built_in_types_need_a_codec_inside() {
    // T444 (D323): `array`, `option` and `Map.t<string, 'a>` implement
    // `Json.Codec` where `'a` does; a type inside without one is named,
    // with `@deriving(Json)` to add. A derive written in Hex is named the
    // same way.
    insta::assert_snapshot!(dump(
        "type secret = {pin: int}\n\
         @deriving(Json)\ntype note = {title: string}\n\
         let s: secret = {pin: 1}\n\
         let n: note = {title: \"x\"}\n\
         let a = Json.toJson([s])\n\
         let b: result<array<option<secret>>, Json.decodeError> = Json.fromJson(Json.null)\n\
         let c = Json.toJson(Map.fromEntries([(\"k\", s)]))\n\
         let d = Json.toJson(Map.fromEntries([(1, n)]))\n\
         let ok = Json.toJson(Map.fromEntries([(\"k\", [Some(n)])]))\n\
         pub trait Encode = {\n  let encode: self => string\n}\n\
         pub derive Encode for record = {\n  let encode = _ => \"\"\n}\n\
         let e = Encode.encode(s)\n"
    ));
}

#[test]
fn json_deriving_errors() {
    insta::assert_snapshot!(dump(
        "type plain = {x: int}\n\
         @deriving(Json)\n@Json.case(\"shout\")\n\
         type bad = {p: plain, f: int => int, n: i32, pair: (int, int), @Json.skip s: int, \
         @Json.default(\"x\") d: int, @Json.default(1) o?: int, @Json.string w: string, \
         @Json.nope q: int, @Json.key(1) k: int, @Json.default(1) u: u8, \
         @Json.default(300u8) v: u8, @Json.default(1.5) x: f32, @Json.string ok: u64}\n\
         @deriving(Json)\ntype same = {a: int, @Json.key(\"a\") b: int}\n\
         @deriving(Json)\ntype box<'a> = {value: 'a}\n\
         @deriving(Json)\ntype id = int\n\
         @deriving(Json)\ntype shape = Circle(plain) | Square({side: plain})\n\
         type loose = {@Json.key(\"x\") y: int}\n\
         let missing = plainToJson\n"
    ));
}

#[test]
fn an_attribute_that_nothing_reads_of_an_optional_field_is_an_error() {
    // D476: `@Json.default` on one did nothing, without a word. So for an
    // attribute of any derive that reads it only of required fields, and not
    // for one that it reads of all, or through `~optional`.
    let source = "trait Shown = { let shown: self => string }\n\
         derive Shown for record = {\n\
           @attribute(Field)\n  let label = (s: string): string => s\n\
           @attribute(Field)\n  let unit = (s: string): string => s\n\
           let shown = value => Fields.map(\n\
             value,\n\
             f => `${f.attrs.label->Option.getOr(f.name)}${f.attrs.unit->Option.getOr(\"\")}`,\n\
             ~optional=f => f.attrs.label->Option.getOr(f.name),\n\
           )->Array.join(\",\")\n\
         }\n\
         @deriving(Shown)\n\
         type fine = {@Shown.label(\"A\") @Shown.unit(\"kg\") a: int, @label(\"B\") b?: int}\n\
         @deriving(Shown)\n\
         type wrong = {@unit(\"kg\") weight?: int}\n\
         @deriving(Json)\n\
         type server = {@Json.default(80) port: int, @Json.default(Some(1)) limit?: int, \
         @default(None) name: option<string>, @Json.key(\"h\") host?: string}\n\
         @deriving(Json)\n\
         type copy = {...server, @Json.string id: u64}\n\
         @deriving(Json)\n\
         type event = Closed | Opened({@Json.default(Some(1)) at?: int})\n";
    insta::assert_snapshot!(dump(source));
}

#[test]
fn types_holding_functions_are_not_compared() {
    insta::assert_snapshot!(dump(
        "type withFn = {f: int => int}\n\
         type handlers = {all: array<int => int>}\n\
         type wrapped = Wrap(withFn) | Empty\n\
         type inline = Named({run: () => unit})\n\
         type box<'a> = {value: 'a}\n\
         let a = (x: withFn) => x == x\n\
         let b = (x: handlers) => Map.fromEntries([(x, 1)])\n\
         let c = (x: wrapped) => compare(x, x)\n\
         let d = (x: inline) => Set.fromArray([x])\n\
         let e = (x: box<int => int>) => x == x\n\
         let fine = (x: box<int>, y: wrapped) => (x == x, `${y}`)\n"
    ));
}

#[test]
fn stdlib_signatures() {
    insta::assert_snapshot!(dump(
        "let a = Int.parse(\"42\")\n\
         let b = [3, 1, 2]->Array.toSorted(compare)\n\
         let c = [1, 2]->Array.map(x => x * 2)->Array.reduce(0, (acc, x) => acc + x)\n\
         let d = \"a,b\"->String.split(\",\")->Array.join(\"-\")\n\
         let e = Some(1)->Option.map(x => x + 1)->Option.getOr(0)\n\
         let f = (r: result<int, string>) => r->Result.mapError(String.length)\n\
         let g = Fs.readText(\"x.txt\")\n\
         let h = compare(\"a\", \"b\")\n\
         let i = Math.sqrt(Math.pi)\n\
         let j = Error.make(\"boom\")->Error.message\n\
         let k = switch Fs.readText(\"x\") {\n| Ok(t) => t\n| Error(Fs.NotFound(p) | Fs.PermissionDenied(p)) => p\n| Error(Fs.Other(m)) => m\n}\n\
         let grow = (n: int) => {\n  let mut xs = []\n  for i in 1 to n { xs->Array.push(i) }\n  [0]->Array.forEach(x => xs->Array.push(x))\n  xs\n}\n\
         let show = () => Console.log([])\n"
    ));
}

#[test]
fn stdlib_errors() {
    insta::assert_snapshot!(dump(
        "let a = Int.parse(42)\n\
         let b = Array.lenght([1])\n\
         let c = [(x: int) => x]->Array.toSorted(compare)\n\
         let d = Console.log(x => x)\n\
         let e = () => {\n  let xs = [1]\n  xs->Array.push(2)\n}\n\
         let f = () => [1]->Array.push(2)\n\
         let g = () => {\n  let mut ys = [1]\n  let add = () => ys->Array.push(1)\n  ys\n}\n\
         let h: int\n"
    ));
}

#[test]
fn try_into_error_t() {
    insta::assert_snapshot!(dump(
        "type myError = Bad(int)\n\
         let load = (): result<int, myError> => Ok(1)\n\
         let run = (): result<int, Error.t> => {\n  let n = try load()\n  let _ = try Fs.readText(\"x\")\n  Ok(n)\n}\n\
         let inferred = (): result<string, Error.t> => {\n  let text = try Fs.readText(\"x\")->Error.context(\"reading x\")\n  Ok(text)\n}\n\
         let failing = (n: int): result<int, Error.t> => {\n  if n < 0 { try Error.fail(\"negative\") }\n  Ok(n)\n}\n\
         let noShow = (r: result<int, int => int>): result<int, Error.t> => {\n  let v = try r\n  Ok(v)\n}\n"
    ));
}

#[test]
fn flag_errors() {
    insta::assert_snapshot!(dump(
        "@deriving(Flag)\ntype nope = Port(int)\n\
         @deriving(Flag)\ntype box<'a> = {port: int}\n\
         type point = {x: int, y: int}\n\
         @deriving(Flag)\ntype host = {name: point}\n\
         let plain = Flag.parse([], ~defaults={x: 1, y: 2})\n\
         let unknown = Flag.parse([])\n\
         let first = Flag.parse\n\
         let partial = Flag.parse(...)\n\
         let wrap = (args: array<string>, d: 'a): result<'a, Flag.flagError> => Flag.parse(args, ~defaults=d)\n"
    ));
}

#[test]
fn flag_attributes_and_types() {
    // T140 (D126): choices, arrays and `@Flag.rest` are flags; the
    // attributes are checked, and no two fields share a flag.
    insta::assert_snapshot!(dump(
        "type level = Debug | Info\n\
         type shape = Circle(int) | Dot\n\
         @deriving(Flag)\ntype good = {@Flag.short(\"p\") port: int, level: level, tag: array<string>, @Flag.rest files: array<string>}\n\
         @deriving(Flag)\ntype bad = {\n\
           @Flag.short(\"port\") a: int,\n\
           @Flag.name(\"--b\") b: int,\n\
           @Flag.help(1) c: int,\n\
           @Flag.rest d: array<int>,\n\
           @Flag.loud e: int,\n\
           f: array<bool>,\n\
           g: shape,\n\
           help: bool,\n\
           @Flag.short(\"x\") h: int,\n\
           @Flag.short(\"x\") i: int,\n\
           @Flag.name(\"h\") j: int,\n\
         }\n\
         type plain = {@Flag.short(\"q\") quiet: bool}\n"
    ));
}

#[test]
fn a_flag_that_turns_another_off() {
    // `--no-cache` cleared `cache`, and nothing could set `noCache`.
    insta::assert_snapshot!(dump(
        "@deriving(Flag)\ntype a = {cache: bool, noCache: bool}\n\
         @deriving(Flag)\ntype b = {noCache: string, cache?: bool}\n\
         @deriving(Flag)\ntype c = {cache: int, noCache: bool}\n"
    ), @r#"
error: `cache` and `noCache` both use the flag `--no-cache`
 --> test.hex:2:24
  |
2 | type a = {cache: bool, noCache: bool}
  |           ----- `cache` uses it too
  |                        ^^^^^^^ this is already used
  |
  = help: rename one of the fields, or give it `@Flag.name`: `--no-cache` turns `--cache` off

error: `noCache` and `cache` both use the flag `--no-cache`
 --> test.hex:4:28
  |
4 | type b = {noCache: string, cache?: bool}
  |           ------- `noCache` uses it too
  |                            ^^^^^ this is already used
  |
  = help: rename one of the fields, or give it `@Flag.name`: `--no-cache` turns `--cache` off
"#);
}

#[test]
fn an_i64_is_no_column() {
    // It was taken for an `int`, which could then not be compiled.
    insta::assert_snapshot!(dump(
        "@deriving(Query.Table)\n@name(\"rows\")\ntype row = {@primary id: int, v: i64, w?: i64}\n"
    ), @r#"
error: the field `v` cannot be a column
 --> test.hex:3:31
  |
3 | type row = {@primary id: int, v: i64, w?: i64}
  |                               ^ `i64` has no column
  |
  = help: write `int`: a column holds 64-bit numbers

error: the field `w` cannot be a column
 --> test.hex:3:39
  |
3 | type row = {@primary id: int, v: i64, w?: i64}
  |                                       ^ `i64` has no column
  |
  = help: write `int`: a column holds 64-bit numbers
"#);
}

#[test]
fn traits_are_declared() {
    // T98: each operation gets its type, generic in `self` and the
    // trait's parameters.
    insta::assert_snapshot!(dump(
        "pub trait Describe = {\n  let describe: self => string\n  let named: (self, string) => self\n}\n\
         trait Container<'a> = {\n  let first: self => option<'a>\n  let size: self => int\n}\n\
         let ok = 1\n"
    ));
}

#[test]
fn trait_declaration_errors() {
    // T98: a built-in trait's name, an operation declared twice or without
    // `self`, a type variable that is not the trait's, a trait defined
    // twice, and `self` outside a trait.
    insta::assert_snapshot!(dump(
        "trait Show = {\n  let show: self => string\n}\n\
         trait Describe = {\n  let describe: self => string\n  let describe: self => int\n  \
         let answer: int\n  let pick: 'b => self\n}\n\
         trait Describe = {\n  let again: self => string\n}\n\
         let wrong = (x: self): int => 1\n"
    ));
}

#[test]
fn calls_through_traits() {
    // T100, D70: through the trait's name, with `where` or bounds inferred,
    // `impl`s of generic types whose bounds pass on, and trait arguments
    // the type decides.
    insta::assert_snapshot!(dump("trait Describe = {\n  let describe: self => string\n  let named: (self, string) => self\n}\n\ntype point = {x: int, y: int, label: string}\n\nimpl Describe for point = {\n  let describe = p => `${p.label}(${p.x}, ${p.y})`\n  let named = (p, label) => {...p, label}\n}\n\nimpl Describe for int = {\n  let describe = n => `int ${n}`\n  let named = (n, _) => n\n}\n\ntype box<'a> = {value: 'a}\n\nimpl Describe for box<'a> where 'a: Describe = {\n  let describe = b => `box of ${b.value->Describe.describe}`\n  let named = (b, label) => {value: b.value->Describe.named(label)}\n}\n\nlet twice = (x: 'a): string where 'a: Describe => `${Describe.describe(x)} ${x->Describe.describe}`\n\nlet inferred = x => Describe.describe(Describe.named(x, \"renamed\"))\n\ntrait Container<'a> = {\n  let first: self => option<'a>\n}\n\nimpl Container<int> for array<int> = {\n  let first = xs => xs->Array.get(0)\n}\n"));
}

#[test]
fn calls_through_traits_errors() {
    // T100: a type with no `impl`, a variable without `where`, an `impl`'s
    // bound that fails inside, and a trait argument the type decides.
    insta::assert_snapshot!(dump("trait Describe = {\n  let describe: self => string\n}\n\ntype point = {x: int}\ntype box<'a> = {value: 'a}\n\nimpl Describe for point = {\n  let describe = p => `point ${p.x}`\n}\n\nimpl Describe for box<'a> where 'a: Describe = {\n  let describe = b => `box of ${b.value->Describe.describe}`\n}\n\ntrait Container<'a> = {\n  let first: self => option<'a>\n}\n\nimpl Container<int> for array<int> = {\n  let first = xs => xs->Array.get(0)\n}\n\nlet noImpl = () => Describe.describe(\"text\")\n\nlet noBound = (x: 'a): string => Describe.describe(x)\n\nlet deep = () => Describe.describe({value: \"inner\"})\n\nlet wrongArg = (): option<string> => [1]->Container.first\n"));
}

#[test]
fn trait_parameters_only_an_impl_decides() {
    // B7: an operation whose type leaves out a trait parameter, as `size`
    // of `Sized<'a>`, is called like any other: the `impl` found for the
    // type decides the parameter, also through `where`, an inferred bound
    // and a function value. A type with no `impl` is still an error.
    insta::assert_snapshot!(dump(
        "trait Sized<'a> = {\n  let size: self => int\n  let first: self => option<'a>\n}\n\
         type bag = {items: array<string>}\n\
         type box<'t> = {value: 't}\n\
         impl Sized<string> for bag = {\n  let size = b => b.items->Array.length\n  \
         let first = b => b.items->Array.at(0)\n}\n\
         impl Sized<'t> for box<'t> = {\n  let size = _ => 1\n  let first = b => Some(b.value)\n}\n\
         let direct = (b: bag) => (b->Sized.size, Sized.size({value: 1.5}))\n\
         let bounded = (x: 'a): int where 'a: Sized => x->Sized.size\n\
         let inferred = x => Sized.size(x) + 1\n\
         let mapped = (bs: array<bag>) => bs->Array.map(Sized.size)\n\
         let firstOf = (b: bag) => (bounded(b), inferred({value: \"s\"}), b->Sized.first)\n\
         let noImpl = () => \"text\"->Sized.size\n\
         let noBound = (x: 'a): int => Sized.size(x)\n"
    ));
}

#[test]
fn local_lets_are_generic_in_their_own_type_variables() {
    // B11, D220: a type variable a local `let` names first is that `let`'s
    // own, so the local function is generic in it, also with `where` and
    // `let rec`, and a later `let` may reuse the name. One an enclosing
    // annotation names stays the enclosing one's, and a local `let` that
    // is not a function gets no generic type.
    insta::assert_snapshot!(dump(
        "let outer = (x: 'a): ('a, int) => {\n  \
         let pair = (y: 'b): ('a, 'b) => (x, y)\n  \
         let id = (z: 'b): 'b => z\n  \
         let twice = (v: 'c): string where 'c: Show => `${v}${v}`\n  \
         let rec size = (xs: array<'d>, n: int): int => if n >= xs->Array.length { n } else { size(xs, n + 1) }\n  \
         let (a, _) = pair(1)\n  \
         let (_, s) = pair(\"s\")\n  \
         (a, id(1) + String.length(id(s)) + String.length(twice(2)) + size([1.5], 0) + size([s], 0))\n\
         }\n\
         let enclosing = (x: 'a): 'a => {\n  let keep = (y: 'a): 'a => y\n  keep(1)\n}\n\
         let computed = (): int => 3\n\
         let notAFunction = (): int => {\n  let y: 'b = computed()\n  y\n}\n"
    ));
}

#[test]
fn a_let_computed_once_has_one_type_through_every_name() {
    // `Shared.make([])` runs once, so its element type is one type, still
    // to be found. A later `let` that names the value, in a closure, an
    // alias, a pattern or a `let rec`, must not become generic in it:
    // reading an `int` back as a `string` through one crashed.
    insta::assert_snapshot!(dump(
        r#"let closure = () => {
  let s = Shared.make([])
  let get = () => s->Shared.get
  let _ = s->Shared.update(_ => [7])
  let n: array<string> = get()
  n
}
let alias = () => {
  let s = Shared.make([])
  let t = s
  let _ = t->Shared.update(_ => ["a"])
  let n: array<int> = t->Shared.get
  n
}
let channel = () => {
  let (tx, rx) = Channel.bounded(4)
  let receive = () => rx->Channel.receive
  tx->Channel.send(7)
  let n: option<string> = receive()
  n
}
let mutable = () => {
  let mut xs = []
  let ys = xs
  xs->Array.push("a")
  let n: array<int> = ys
  n
}
let recursive = () => {
  let rec s = Shared.make([])
  let get = () => s->Shared.get
  let _ = s->Shared.update(_ => [7])
  let n: array<string> = get()
  n
}
let top = Shared.make([])
let getTop = () => top->Shared.get
let putTop = () => top->Shared.update(_ => [7])
let wrongTop = (): array<string> => getTop()
"#
    ));
}

#[test]
fn what_a_trait_gives_has_one_type_for_one_value() {
    // The type of `x` decides what `Holder.held(x)` gives, so a local
    // function that reads it is not generic in that, whether `x` is known
    // to be a `Holder` before the function or from it. A function that
    // takes the holder itself still is.
    insta::assert_snapshot!(dump(
        r#"trait Holder<'a> = {
  let held: self => 'a
}
type box = {n: int}
type label = {s: string}
impl Holder<int> for box = {
  let held = b => b.n
}
impl Holder<string> for label = {
  let held = l => l.s
}
let wrong = x => {
  let g = () => Holder.held(x)
  let a: int = g()
  let b: string = g()
  (a, b)
}
let wrongLater = x => {
  let y = x
  let g = () => Holder.held(y)
  let a: int = g()
  let b: string = g()
  (a, b)
}
let right = x => {
  let g = () => Holder.held(x)
  (g(), g())
}
let generic = () => {
  let g = x => Holder.held(x)
  (g({n: 1}), g({s: "a"}))
}
let used = right({n: 1})
"#
    ));
}

#[test]
fn a_let_computed_once_can_be_read_through_other_names() {
    // The same shapes used at one type, and a function that is still
    // generic beside them.
    insta::assert_snapshot!(dump(
        r#"let used = () => {
  let s = Shared.make([])
  let t = s
  let get = () => t->Shared.get
  let pair = x => (x, get())
  let _ = s->Shared.update(_ => [7])
  (pair("a"), pair(true))
}
let make = () => {
  let s = Shared.make([])
  let get = () => s->Shared.get
  (s, get)
}
let two = () => {
  let (a, _) = make()
  let (b, _) = make()
  (a->Shared.update(_ => [1]), b->Shared.update(_ => ["b"]))
}
let empty = []
let both = (empty->Array.concat([1]), empty->Array.concat(["a"]))
"#
    ));
}

#[test]
fn integer_modules_have_one_shape() {
    // T149 (D92): every integer module is written from one template; the
    // conversions to and from `int` are total or an `option` by width, and
    // a function with an optional argument, given as a value, says to use
    // `_`.
    insta::assert_snapshot!(dump(
        r#"let parse8 = I8.parse
let format = U64.toString
let narrow = I32.fromInt
let wide = I64.fromInt
let back = U64.toInt
let small = U16.toInt
let shift = I128.shiftLeft
let checked = U8.checkedMul
let range = (Int.minValue, U128.maxValue)
let bits = Int.bitXor(Int.bitAnd(12, 10), Int.bitNot(0))
let parsed = ["1", "x"]->Array.map(Int.parse(_))
let wrong = ["1"]->Array.map(Int.parse)
let mixed = I8.bitAnd(1i8, 1)
"#
    ));
}

#[test]
fn arrays_change_in_place_like_javascript() {
    // T152 (D92): the functions that change an array need a `let mut`,
    // and suggest the `to...` form; `Array.sort(xs)` and `sortBy` say
    // what replaced them.
    insta::assert_snapshot!(dump(
        r#"let popped = () => {
  let mut xs = [1, 2]
  let last = xs->Array.pop
  xs->Array.sort((a, b) => a - b)
  (last, xs->Array.shift, xs->Array.at(-1), xs->Array.toSorted(compare))
}
let plain = () => {
  let xs = [2, 1]
  xs->Array.sort(compare)
  xs
}
let temporary = () => [2, 1]->Array.reverse
let filled = () => {
  let ys = [1]
  ys->Array.fill(0)
}
let old = [2, 1]->Array.sort
let older = [2, 1]->Array.sortBy(compare)
let found = ["a"]->Array.indexOf("a")
let pairs = [1]->Array.entries
"#
    ));
}

#[test]
fn math_float_and_char_signatures() {
    // T150 (D92): `Math` as in JS, with `min`/`max`/`clamp` by Ord; `Float`
    // and `F32` from one template; `Char`. `Float.pi` and `Float.sqrt`
    // moved to `Math`, and `Math.random` points to `Crypto`.
    insta::assert_snapshot!(dump(
        r#"let round = Math.round
let hyp = Math.hypot(3.0, 4.0)
let small = Math.min(1, 2)
let word = Math.clamp("m", "a", "k")
let fixed = Float.toFixed(1.5, 2)
let exp = Float.toExponential(1.5, ~digits=1)
let whole = Float.toInt(2.5)
let narrow = F32.fromFloat(0.1)
let wide = F32.toFloat(0.5f32)
let total = F32.sum([0.5f32])
let code = Char.fromCodePoint(65)
let upper = Char.toUpperCase('a')
let old = Float.pi
let root = Float.sqrt(2.0)
let random = Math.random()
let wrong = Math.abs(3)
"#
    ));
}

#[test]
fn bytes_signatures_like_node_buffer() {
    // T118 (D94): `Bytes` as Node's `Buffer`. `Bytes.Builder` is gone and
    // `Encoding` moved into `Bytes`; both point to the new names, and the
    // `write...` functions need a `let mut` buffer.
    insta::assert_snapshot!(dump(
        r#"let b = Bytes.alloc(4)
let part = b->Bytes.slice(-2, 4)
let first = b->Bytes.at(-1)
let both = Bytes.concat([b, part])
let n = b->Bytes.readUInt32BE(0)
let big = b->Bytes.readUInt64LE(0)
let text = b->Bytes.toBase64(~alphabet=Bytes.Base64Url)
let back = Bytes.fromBase64(text)
let wide = Bytes.fromString("hi", ~encoding=Bytes.Utf16le)
let decoded = wide->Bytes.toString(~encoding=Bytes.Utf16le)
let old = Bytes.Builder.withCapacity(1)
let encoded = Encoding.base64(b)
let fixed = () => b->Bytes.writeUInt8(0, 1)
"#
    ));
}

#[test]
fn net_dns_and_dgram_signatures() {
    // T119 (D94): `Net`, `Dns` and `Dgram` as Node's `net`, `dns` and
    // `dgram`, with calls that give a `result` instead of callbacks.
    // Sockets are opaque, and hold a function so that Eq rejects them.
    insta::assert_snapshot!(dump(
        r#"let server = Net.listen(~port=0)
let served = Net.serve(conn => conn->Net.Socket.write(Bytes.alloc(1)), ~port=8080)
let conn = Net.connect(~port=80, ~timeout=Duration.seconds(1))
let read = (s: Net.Socket.t) => s->Net.Socket.read
let at = (s: Net.Server.t) => s->Net.Server.address
let code = (e: Net.netError) => Net.code(e)
let found = Dns.lookup("localhost")
let all = Dns.lookupAll("localhost")
let udp = Dgram.createSocket(Dgram.Udp4)
let got = udp->Dgram.receive
let same = (a: Net.socket, b: Net.socket) => a == b
let made = Net.SocketHandle(() => ())
"#
    ));
}

#[test]
fn url_signatures_like_whatwg() {
    // T120 (D94): `Url` as WHATWG's `URL` and `URLSearchParams`. Getters
    // are named as JS's properties, setters change a `let mut` URL in
    // place, and `Url.t` is opaque.
    insta::assert_snapshot!(dump(
        r#"let parsed = Url.parse("https://example.com/a", ~base="https://b/")
let ok = Url.canParse("x")
let port = (u: Url.t) => u->Url.port
let path = (u: Url.t) => u->Url.pathname
let params = Url.SearchParams.fromString("a=1")
let first = params->Url.SearchParams.get("a")
let decoded = Url.decodeURIComponent("%20")
let encoded = Url.encodeURIComponent(" ")
let fixed = (u: Url.t) => u->Url.setPathname("/x")
let scheme = (u: Url.t) => u.scheme
"#
    ));
}

#[test]
fn builtin_impls_are_checked() {
    // T101 (D77, D78): `impl`s of the built-in traits. Eq gives `==` to a
    // type that holds a function; Ord alone keeps the structural Eq; Num
    // gives the operators; Iterable gives `for`; From gives `try`. Calls
    // through the built-in traits need the trait, as an operator does.
    insta::assert_snapshot!(dump(
        r#"type user = {id: int, name: string}

impl Eq for user = {
  let equal = (a, b) => a.id == b.id
}

impl Hash for user = {
  let hash = u => hash(u.id)
}

type withFn = {run: int => int}

impl Eq for withFn = {
  let equal = (_, _) => true
}

type byName = {name: string, id: int}

impl Ord for byName = {
  let compare = (a, b) => compare(a.name, b.name)
}

type money = {cents: int}

impl Num for money = {
  let add = (a, b) => {cents: a.cents + b.cents}
  let subtract = (a, b) => {cents: a.cents - b.cents}
  let multiply = (a, b) => {cents: a.cents * b.cents}
  let divide = (a, b) => {cents: a.cents / b.cents}
  let remainder = (a, b) => {cents: a.cents % b.cents}
  let negate = m => {cents: -m.cents}
}

type stack<'a> = {items: array<'a>}

impl Iterable<'a> for stack<'a> = {
  let toArray = s => s.items
}

type dbError = Timeout
type appError = Db(string) | Other(int)

impl From<dbError> for appError = {
  let from = _ => Db("timeout")
}

impl From<int> for appError = {
  let from = n => Other(n)
}

let load = (): result<int, dbError> => Error(Timeout)
let code = (): result<int, int> => Error(3)

let sameUser = (a: user, b: user) => a == b
let lookup = (m: Map.t<user, int>, u: user) => m->Map.get(u)
let sameFns = (a: withFn, b: withFn) => a != b
let sortNames = (xs: array<byName>) => xs->Array.toSorted(compare)
let total = (a: money, b: money) => -(a + b) * b
let firstWord = (s: stack<string>) => {
  for word in s {
    return Some(word)
  }
  None
}
let both = (): result<int, appError> => {
  let a = try load()
  let b = try code()
  Ok(a + b)
}
let shown = x => Show.show(x)
let equalVia = (a, b) => Eq.equal(a, b)
let ordered = (a: user, b: user) => Hash.hash(a) + Ord.compare(1, 2)
let summed = (a, b) => Num.add(a, b)
"#
    ));
}

#[test]
fn impls_reach_the_types_that_hold_them() {
    // An `impl Eq` gives `==` to the types that hold the type too: one
    // with `@noEq`, and one that holds a function. Those types get no
    // structural `Ord` or `Hash` from it (D78), also through fields.
    insta::assert_snapshot!(dump(
        r#"@noEq
type money = {cents: int}

impl Eq for money = {
  let equal = (a, b) => a.cents == b.cents
}

type wallet = {m: money, owner: string}

type handler = {name: string, run: int => int}

impl Eq for handler = {
  let equal = (a, b) => a.name == b.name
}

type routes = {main: handler, extra: array<handler>}

type user = {id: int}

impl Eq for user = {
  let equal = (a, b) => a.id == b.id
}

type team = {lead: user}

let sameWallet = (a: wallet, b: wallet) => a == b
let sameRoutes = (a: routes, b: routes) => a == b
let sameTeam = (a: team, b: team) => a == b
let walletKey = (m: Map.t<wallet, int>, w: wallet) => m->Map.get(w)
let teamOrder = (xs: array<team>) => xs->Array.toSorted(compare)
"#
    ));
}

#[test]
fn builtin_impl_errors() {
    // T101 (D78): a type with its own Eq has no structural Ord or Hash;
    // Num and `for` suggest the `impl`; an `impl` twice, a wrong type,
    // a missing operation; `From` twice for one pair, also with
    // `@deriving(From)`; `Iterable` in `where`; a generic `impl`'s bound
    // that fails in `for`.
    insta::assert_snapshot!(dump(
        r#"type user = {id: int}

impl Eq for user = {
  let equal = (a, b) => a.id == b.id
}

impl Eq for user = {
  let equal = (_, _) => true
}

impl Show for user = {
  let show = u => u.id
}

type money = {cents: int}

impl Ord for money = {
}

type bag = {items: array<int>}

type dbError = Timeout
type appError = Db(string)

impl From<dbError> for appError = {
  let from = _ => Db("a")
}

impl From<dbError> for appError = {
  let from = _ => Db("b")
}

@deriving(From)
type wrapped = Wrapped(dbError)

impl From<dbError> for wrapped = {
  let from = e => Wrapped(e)
}

type box<'a> = {value: 'a}

impl Iterable<'a> for box<'a> where 'a: Eq = {
  let toArray = b => [b.value]
}

let sorted = (xs: array<user>) => xs->Array.toSorted(compare)
let lookup = (m: Map.t<user, int>, u: user) => m->Map.get(u)
let sum = (a: bag, b: bag) => a + b
let walk = (b: bag) => {
  for x in b {
    Console.log(x)
  }
}
let generic = (x: 'a): unit where 'a: Iterable => ()
let functions = () => {
  for f in ({value: (x: int) => x}) {
    Console.log(f(1))
  }
}
"#
    ));
}

#[test]
fn impls_are_checked() {
    // T99: each operation has the trait's type with `self` the type,
    // which guides inference; generic types with `where`, trait arguments.
    insta::assert_snapshot!(dump("trait Describe = {\n  let describe: self => string\n  let named: (self, string) => self\n}\n\ntype point = {x: int, y: int, label: string}\n\nimpl Describe for point = {\n  let describe = p => `(${p.x}, ${p.y})`\n  let named = (p, label) => {...p, label}\n}\n\ntype box<'a> = {value: 'a}\n\nimpl Describe for box<'a> where 'a: Show = {\n  let describe = b => `box ${b.value}`\n  let named = (b, _) => b\n}\n\ntrait Container<'a> = {\n  let first: self => option<'a>\n}\n\nimpl Container<int> for array<int> = {\n  let first = xs => xs->Array.get(0)\n}\nlet shown = 1\n"));
}

#[test]
fn impl_errors() {
    // T99: a wrong type, an operation the trait does not declare or one
    // missing, an `impl` twice, a missing bound, a bound off the type, an
    // operation twice, an unknown trait, and the trait's type arguments.
    // An `impl` of a built-in trait is fine since T101.
    insta::assert_snapshot!(dump("trait Describe = {\n  let describe: self => string\n  let named: (self, string) => self\n}\n\ntype point = {x: int, y: int}\ntype box<'a> = {value: 'a}\n\nimpl Describe for point = {\n  let describe = p => p.x\n  let extra = 1\n}\n\nimpl Describe for point = {\n  let describe = p => \"again\"\n  let named = (p, _) => p\n}\n\nimpl Describe for box<'a> = {\n  let describe = b => `box ${b.value}`\n  let named = (b, _) => b\n}\n\nimpl Describe for int where 'b: Show = {\n  let describe = n => \"int\"\n  let describe = n => \"twice\"\n  let named = (n, _) => n\n}\n\nimpl Describes for point = {\n  let describe = p => \"x\"\n}\n\nimpl Show for point = {\n  let show = p => \"p\"\n}\n\ntrait Container<'a> = {\n  let first: self => option<'a>\n}\n\nimpl Container for array<int> = {\n  let first = xs => xs->Array.get(0)\n}\n"));
}

#[test]
fn impls_live_with_their_trait_or_type() {
    // T99, §8: in the trait's module or the type's.
    insta::assert_snapshot!(dump("module Text = {\n  pub trait Describe = {\n    let describe: self => string\n  }\n  impl Describe for int = {\n    let describe = n => `int ${n}`\n  }\n}\n\nmodule Shapes = {\n  pub type point = {x: int}\n  impl Text.Describe for point = {\n    let describe = p => `point ${p.x}`\n  }\n  pub type circle = {r: float}\n}\n\nmodule Elsewhere = {\n  impl Text.Describe for Shapes.circle = {\n    let describe = c => \"circle\"\n  }\n  impl Text.Describe for string = {\n    let describe = s => s\n  }\n}\n\ntype box<'a> = {value: 'a}\nimpl Text.Describe for box<'a> where 'a: Show = {\n  let describe = b => `${b.value}`\n}\n"));
}

#[test]
fn opt_outs_keep_show() {
    // T102: `@noShow` still has Show and Eq. `@noEq` still has Show, and an
    // `impl Eq` gives equality back. `try` can convert a hidden error.
    insta::assert_snapshot!(dump(
        "@noShow\n\
         type secret = {value: string}\n\
         @noShow\n\
         opaque type apiKey = string\n\
         @noEq\n\
         type money = {cents: int}\n\
         impl Eq for money = {\n  let equal = (a, b) => a.cents == b.cents\n}\n\
         impl Show for secret = {\n  let show = _ => \"secret\"\n}\n\
         type user = {name: string, password: secret}\n\
         let shown = (s: secret) => `${s}`\n\
         let same = (s: secret) => s == s\n\
         let key = (k: apiKey) => `${k}`\n\
         let paid = (a: money, b: money) => a == b\n\
         let person = (u: user) => u == u\n\
         let fail = (s: secret): result<int, secret> => Error(s)\n\
         let run = (): result<int, Error.t> => {\n  let n = try fail({value: \"x\"})\n  Ok(n)\n}\n"
    ));
}

#[test]
fn opt_out_errors() {
    // T102: `@noEq` removes Eq, Ord and Hash, including through a type that
    // holds one, and as a `Map` or `HashMap` key. A transparent alias is
    // not a type of its own. The attributes belong on a type, with no
    // arguments. An `impl Eq` does not restore Ord (D78).
    insta::assert_snapshot!(dump(
        "@noEq\n\
         type key = {id: int}\n\
         @noShow\n\
         type password = string\n\
         @noEq\n\
         type id = int\n\
         @noShow()\n\
         type t = {x: int}\n\
         @noEq\n\
         let n = 1\n\
         type bad = {@noShow value: string}\n\
         type user = {name: string, key: key}\n\
         type bag = {keys: array<key>}\n\
         type wrap = Wrap(key) | Missing\n\
         type inline = Named({id: key})\n\
         type box<'a> = {value: 'a}\n\
         @noEq\n\
         type hide<'a> = {value: 'a}\n\
         @noEq\n\
         type money = {cents: int}\n\
         impl Eq for money = {\n  let equal = (a, b) => a.cents == b.cents\n}\n\
         let eq = (k: key) => k == k\n\
         let less = (k: key) => k < k\n\
         let ordered = (k: key) => compare(k, k)\n\
         let hashed = (k: key) => Map.fromEntries([(k, 1)])\n\
         let held = (u: user) => u == u\n\
         let bagged = (b: bag) => b == b\n\
         let listed = (xs: array<key>) => xs == xs\n\
         let paired = (p: (key, int)) => p == p\n\
         let wrapped = (w: wrap) => w == w\n\
         let inlined = (x: inline) => x == x\n\
         let optional = (o: option<key>) => o == o\n\
         let boxed = (b: box<key>) => b == b\n\
         let hidden = (h: hide<int>) => h == h\n\
         let shown = (k: key) => `${k}`\n\
         let same = (a: money, b: money) => a == b\n\
         let order = (a: money) => a < a\n\
         @noEq\n\
         opaque type token = string\n\
         let tokens = (a: token) => a == a\n\
         let asString = (a: token): string => a\n"
    ));
}

#[test]
fn no_wildcard_switches() {
    // D267 (v): outside test files, no `_` in a `switch` arm may stand for
    // a `@noWildcard` variant, alone, in a tuple at any depth, or as a
    // payload; the error names the constructors that `_` swallows. A name
    // the case does not use counts as `_` (plain, `_other`, a record
    // shorthand, over a tuple); one used in the body, in the guard alone or
    // in a closure is fine, as are a `_` over an unmarked type, a field
    // left out, `Cart as c` and `let ... else`. `_ as rest` is one error.
    insta::assert_snapshot!(dump(
        "@noWildcard\n\
         type status = Cart | AwaitingPayment | Paid\n\
         type actor = User | Admin\n\
         @noWildcard\n\
         type action = Checkout(actor) | Cancel(actor) | Expire\n\
         type nope = Nope\n\
         type order = {status: status, total: int}\n\
         let handle = (a: action): result<status, nope> => switch a {\n  \
         | Checkout(User) => Ok(Paid)\n  | Checkout(_) | Cancel(_) | Expire => Error(Nope)\n}\n\
         let step = (s: status, a: action): result<status, nope> =>\n  switch (s, a) {\n  \
         | (Cart, Checkout(_)) => Ok(AwaitingPayment)\n  \
         | (Cart, _) => Error(Nope)\n  \
         | (Paid, a) => handle(a)\n  \
         | _ => Error(Nope)\n  }\n\
         let first = (o: option<status>) => switch o {\n  | Some(_) => 1\n  | None => 0\n}\n\
         let one = (s: status) => switch s {\n  | Cart | Paid => 1\n  | _ => 2\n}\n\
         let named = (s: status) => switch s {\n  | Cart => 1\n  | other => 2\n}\n\
         let underscored = (s: status) => switch s {\n  | Cart => 1\n  | _other => 2\n}\n\
         let field = (o: order) => switch o {\n  | {status: Cart, total: 0} => 0\n  \
         | {status: _, total} => total\n}\n\
         let leftOut = (o: order) => switch o {\n  | {total: 0} => 0\n  | {total} => total\n}\n\
         let nested = (p: ((status, int), bool)) => switch p {\n  | ((Cart, _), _) => 1\n  \
         | (_, true) => 2\n  | _ => 3\n}\n\
         let guarded = (s: status, n: int) => switch s {\n  | Cart if n > 0 => 1\n  \
         | Cart | AwaitingPayment | Paid => 2\n  | _ => 3\n}\n\
         let alias = (s: status) => switch s {\n  | Cart as c => 1\n  | _ as rest => 2\n}\n\
         let orElse = (o: option<status>) => {\n  let Some(Cart) = o else {\n    return 0\n  }\n  1\n}\n\
         let guardOnly = (s: status, ok: status => bool) => switch s {\n  | Cart => 1\n  \
         | other if ok(other) => 2\n  | AwaitingPayment | Paid => 3\n}\n\
         let text = (s: status) => switch s {\n  | Cart => \"c\"\n  | AwaitingPayment => \"a\"\n  \
         | Paid => \"p\"\n}\n\
         let later = (s: status) => switch s {\n  | Cart => () => \"cart\"\n  \
         | other => () => text(other)\n}\n\
         let shadowed = (s: status) => switch s {\n  | Cart => \"c\"\n  \
         | other => {\n    let other = Cart\n    text(other)\n  }\n}\n\
         let punned = (o: order) => switch o {\n  | {status: Cart} => 0\n  | {status, total} => total\n}\n\
         let pair = (s: status, a: action) => switch (s, a) {\n  | (Cart, Expire) => 0\n  | both => 1\n}\n"
    ));
}

#[test]
fn no_wildcard_placement_errors() {
    // D267 (v): `@noWildcard` goes on a variant, with no arguments, and
    // combines with `pub`, `opaque`, `@noShow`, `@noEq` and derives.
    insta::assert_snapshot!(dump(
        "@noWildcard\n\
         type point = {x: int}\n\
         @noWildcard\n\
         type other = int\n\
         @noWildcard\n\
         opaque type hidden = string\n\
         @noWildcard(true)\n\
         type args = A | B\n\
         type ctor = @noWildcard C | D\n\
         type field = {@noWildcard x: int}\n\
         @noWildcard\n\
         let n = 1\n\
         @deriving(Json)\n\
         @noWildcard\n\
         @noShow\n\
         @noEq\n\
         pub opaque type kind = Small | Large(int)\n\
         let size = (k: kind) => switch k {\n  | Small => 0\n  | Large(n) => n\n}\n\
         let text = (k: kind) => Json.toJson(k)\n\
         let back = (j: Json.t): result<kind, Json.decodeError> => Json.fromJson(j)\n"
    ));
}

#[test]
fn no_wildcard_follows_the_type_but_not_into_test_files() {
    // D267 (v): a `switch` over a marked `pub` type in another module is
    // checked, and its error names where the type is; the module's test
    // file may write `| _ =>`. Outside its file, an `opaque` marked type has
    // no constructors to name, so `_` stays allowed there.
    let mut loader = hex_types::MemoryLoader::default();
    loader.files.insert(
        "door.hex".into(),
        "@noWildcard\npub type state = Open | Closed | Locked\n\
         @noWildcard\npub opaque type bolt = Up | Down\n\
         pub let up: bolt = Up\n\
         pub let isOpen = (s: state) => switch s {\n  | Open => true\n  | _ => false\n}\n"
            .into(),
    );
    loader.files.insert(
        "door.test.hex".into(),
        "let testRule = () => {\n  let shut = (s: state) => switch s {\n    \
         | Open => false\n    | _ => true\n  }\n  Test.equal(shut(Closed), true)\n}\n"
            .into(),
    );
    loader.files.insert(
        "house.hex".into(),
        "pub let lit = (s: Door.state, night: bool) => switch (s, night) {\n  \
         | (Door.Open, _) => true\n  | (state, true) => Door.isOpen(state)\n  | _ => false\n}\n\
         pub let bolted = (b: Door.bolt) => switch (b, 1) {\n  | (_, 0) => false\n  | _ => true\n}\n"
            .into(),
    );
    let root = SourceFile::new("<tests>", "");
    let parsed = parse(&root);
    let modules = [vec!["Door".to_string()], vec!["House".to_string()]];
    let mut res = hex_types::resolve_tests(&root, &mut loader, &modules);
    let checked = check(&parsed.module, &mut res);
    let files: Vec<&SourceFile> = std::iter::once(&root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    let mut out = String::new();
    for d in res.diagnostics.iter().chain(&checked.diagnostics) {
        out.push('\n');
        out.push_str(&d.render_files(&files));
    }
    insta::assert_snapshot!(out);
}

#[test]
fn not_supported_yet() {
    insta::assert_snapshot!(dump(
        "trait Describe = {\n  let describe: self => string\n}\n\
         impl Show for int = {\n  let show = (n: int) => \"n\"\n}\n\
         @deriving(Json)\ntype a = {x: int}\n\
         @deriving(From, Sql, eq, nope)\ntype b = Wrap(string)\n\
         type c = {@Json.key(\"id\") x: int}\n\
         @memo\nlet e = 1\n"
    ));
}

#[test]
fn derive_spellings_before_d151() {
    // The old spellings of the four derives and of their attributes are
    // errors that give the new one (D151).
    insta::assert_snapshot!(dump(
        "@deriving(json, from, sql, flags)\ntype a = Wrap(int)\n\
         @deriving(Json)\n@json.case(\"snake_case\")\ntype b = {@json.key(\"y\") x: int}\n\
         type c = {@sql.column(\"y\") x: int, @flag.short(\"x\") z: int, @route.get w: int}\n"
    ));
}

#[test]
fn typed_routes_have_their_types() {
    // T172 (D109, D143): `@deriving(Http.Route)` implements the trait for
    // a variant whose constructors carry a method and a path, so the
    // router and `Http.href` take its constructors, and one
    // `switch` answers them.
    insta::assert_snapshot!(dump(
        r#"type state = Open | Done
@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.get("/users/:id") User({id: int})
  | @Http.Route.get("/users/me") Me
  | @Http.Route.get("/search") Search({q?: string, page?: i32})
  | @Http.Route.put("/todos/:state/:title") Todo({state: state, title: string})
  | @Http.Route.delete("/todos") Clear
let handle = (_req: Http.request, route: route) =>
  switch route {
  | Home | Me | Clear => Ok(Http.text("page"))
  | User({id}) => Ok(Http.text(`${id}`))
  | Search({q, page}) => Ok(Http.text(`${q} ${page}`))
  | Todo({state, title}) => Ok(Http.text(`${state} ${title}`))
  }
let app: Http.router<string> = Http.router()->Http.routes(handle)
let link = Http.href(User({id: 3}))
let parsed: option<route> = Http.Route.parse(Http.Request.get("/"))
let method = Http.Route.method(Clear)
"#
    ));
}

#[test]
fn an_empty_block_is_a_record_where_one_is_expected() {
    // D331 (1), T429: where a record whose fields are all optional is
    // expected, `{}` is that record, every field `None`: as a constructor's
    // payload, under an annotation, as an argument, as a field and as a
    // function's result, and inside `Some` where an `option` of it is
    // expected (T430). Anywhere else it is an empty block, `unit`, also
    // inside `Some` with no expected type. A record with a required field
    // still gets the message of D260, which names its fields; a `{}` that
    // is `unit` by the time it meets a record gets no help.
    insta::assert_snapshot!(dump(
        r#"@deriving(Http.Route)
type route =
  | @Http.Route.get("/") Home
  | @Http.Route.get("/search") Search({q?: string, page?: int})
type opts = {limit?: int, verbose?: bool}
type user = {name: string, age?: int, email: string}
type outer = {inner: opts, label: string}
let render = (o: opts) => o.limit->Option.getOr(10)
let defaults = (): opts => {}
let link = Http.href(Search({}))
let fine = Http.href(Search({q: ?None}))
let o: opts = {}
let n = render({})
let nested: outer = {inner: {}, label: "x"}
let some: option<opts> = Some({})
let u = {}
let s = Some({})
let ann: user = {}
let unit_given: user = ()
let later: opts = u
"#
    ));
}

#[test]
fn typed_routes_check_their_paths() {
    // T172: a `:param` that names no field, a parameter of a type text
    // cannot be read into, and two routes that the same request matches
    // are errors at the path or the field (D109); so are a path without
    // `/`, an empty segment, a parameter both in the path and optional, a
    // constructor without a route or with two, values without names, and
    // an argument that is not a string literal.
    insta::assert_snapshot!(dump(
        r#"type point = {x: int}
@deriving(Http.Route)
type route =
  | @Http.Route.get("/users/:id") User({name: string})
  | @Http.Route.get("/points") Points({at: point, tags: array<string>})
  | @Http.Route.get("/a/:x/b") A({x: int})
  | @Http.Route.get("/a/:y/b") B({y: string})
  | @Http.Route.post("/a/:x/b") C({x: int})
  | @Http.Route.get("/a/me/b") Me
  | @Http.Route.get("nowhere") Bad
  | @Http.Route.get("/x//y") Empty
  | @Http.Route.patch("/n/:n") Optional({n?: int})
  | Missing
  | @Http.Route.get("/t") @Http.Route.post("/t") Twice
  | @Http.Route.get("/p") Pair(int, int)
  | @Http.Route.get(path) Variable
let path = "/v"
"#
    ));
}

#[test]
fn query_routes_are_routes() {
    // T243 (D191): `@Http.Route.query` is a route like the others, with a
    // path and a record of parameters; the same path with the same method
    // twice is an error, with another method it is not, and `Http.href`
    // takes a value of that type but not a string.
    insta::assert_snapshot!(dump(
        r#"@deriving(Http.Route)
type route =
  | @Http.Route.query("/people") Find({q: string})
  | @Http.Route.query("/people") Again({q: string})
  | @Http.Route.get("/people") People
  | @Http.Route.quary("/oops") Typo
let link = Http.href(Find({q: "a"}))
let wrong = Http.href("/people")
"#
    ));
}

#[test]
fn typed_routes_are_a_variant_with_routes() {
    // T172: the derive needs a variant, without type parameters; its
    // attributes go on constructors, and it is not also implemented by
    // hand (D152). A route type without `Http.Route` gives no route, and a
    // switch over the routes misses none.
    insta::assert_snapshot!(dump(
        r#"@deriving(Http.Route)
type page = {path: string}
@deriving(Http.Route)
type box<'a> = | @Http.Route.get("/") Box({id: int})
@deriving(Http.Route)
@Http.Route.get("/")
type home = | @Http.Route.get("/") Home
@deriving(Http.Route)
type hand = | @Http.Route.get("/") Hand
impl Http.Route for hand = {
  let parse = _ => None
  let method = _ => "GET"
  let href = _ => "/"
}
@deriving(Http.Route)
type route = | @Http.Route.get("/") Index | @Http.Route.get("/about") About
type plain = | @Http.Route.get("/") Plain
let handle = (_req: Http.request, route: route) =>
  switch route {
  | Index => Ok(Http.text("index"))
  }
let app: Http.router<string> = Http.router()->Http.routes(handle)
let link = Http.href(Plain)
"#
    ));
}

#[test]
fn tables_have_their_names_and_types() {
    // T179 (D102, D153): `@deriving(Query.Table)` gives a record the value
    // of its table, named by `@name` or like the type, and the type of a
    // row to insert, in which what the database fills in is optional. It
    // needs no `@deriving(Sql)`, also with a `Date.t`; attributes are short
    // or full (D177), and the trait gives the table to generic code.
    insta::assert_snapshot!(dump(
        r#"type status = Active | Deleted
@deriving(Query.Table)
@name("users")
type user = {
  @primary @uuid id: string,
  @Query.Table.unique email: string,
  @maxLength(40) name?: string,
  @default(Active) status: status,
  joined: Date.t,
}
@deriving(Query.Table)
type orderLine = {
  @primary id: int,
  @references(user) userId: string,
  note: option<string>,
}
let table = users
let lines = orderLine
let row: userInsert = {email: "ana@example.com", joined: Date.fromTime(0)}
let line: orderLineInsert = {id: 1, userId: "u"}
let name = row.name
let generic = (): Query.table<'a> where 'a: Query.Table => Query.Table.table()
let same: Query.table<user> = generic()
let missing: userInsert = {name: "Ana"}
"#
    ));
}

#[test]
fn table_errors() {
    // T179: a variant with data, a nested record, an array or a narrow
    // number is not a column; attributes in the wrong place, of the wrong
    // type or twice, defaults that do not fit, a reference to a type that
    // is not a table, or to one without a primary key, two primary keys,
    // and a name that cannot name the value, are errors at the field or
    // the attribute. The derive needs a record without type parameters.
    insta::assert_snapshot!(dump(
        r#"type shape = Circle(float) | Square(float)
type point = {x: int, y: int}
type plain = {id: int}
type color = Red | Green
@deriving(Query.Table)
type keyless = {id: int}
@deriving(Query.Table)
@name("Bad Name")
type thing = {
  @primary @primary id: int,
  @primary other: int,
  shape: shape,
  at: point,
  tags: array<string>,
  small: i32,
  @uuid count: int,
  @maxLength(0) title: string,
  @maxLength(5) flag: bool,
  @default("x") n: int,
  @default(Blue) c: color,
  @default(1) maybe?: int,
  @default(0) when: Date.t,
  @column("") empty: string,
  @references(plain) plainId: int,
  @references(nowhere) lost: int,
  @references(keyless) keyId: int,
  @references("x") text: int,
  @default(1) @uuid both: string,
  @primary opt?: int,
  @name("x") field: int,
  @unique(true) u: int,
  @column("a\u{2}z") control: int,
}
@deriving(Query.Table)
type pair = {
  a: int,
  @column("a") b: int,
  @references(pair) c: string,
  @primary id: int,
}
@deriving(Query.Table)
type v = A | B
@deriving(Query.Table)
type g<'a> = {x: 'a}
"#
    ));
}

#[test]
fn tables_fill_in_numbers_and_times() {
    // T239 (D179): `@autoIncrement` on an `int` primary key and
    // `@defaultNow` on a `Date.t` are filled in by the database: the type
    // to insert makes the time optional, and has no field for the number,
    // which the database always gives (D181, T182); `@onDelete` goes
    // beside `@references`. A `type t` names its table with `@name`. Short
    // or full (D177).
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table)
@name("users")
type user = {
  @primary @autoIncrement id: int,
  @defaultNow joined: Date.t,
  name: string,
}
module Post = {
  @deriving(Query.Table)
  @name("posts")
  type t = {
    @primary @Query.Table.autoIncrement id: int,
    @references(user) @onDelete(Cascade) author: int,
    @references(user) @Query.Table.onDelete(SetNull) editor?: int,
    @references(user) @onDelete(Restrict) owner: int,
    @Query.Table.defaultNow at: Date.t,
  }
}
let user: userInsert = {name: "Ana"}
let post: Post.insert = {author: 1, owner: 2}
let full: Post.insert = {id: 3, author: 1, owner: 2, editor: 4, at: Date.fromTime(0)}
let posts = Post.posts
let missing: userInsert = {joined: Date.fromTime(0)}
"#
    ));
}

#[test]
fn table_attribute_errors_of_d179() {
    // T239 (D179): a `type t` without `@name` (in a file of its own the
    // help names the module, see `modules.rs`), whose value and `insert`
    // are still made, so their uses add no errors; `@autoIncrement` off an
    // `int` primary key; `@defaultNow` off a required `Date.t`; `@onDelete`
    // without `@references`, with `SetNull` on a required field, or with
    // an action it does not have; and two ways to fill one column.
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table)
@name("users")
type user = {@primary @uuid id: string}
@deriving(Query.Table)
type t = {@primary id: int}
let row: insert = {id: 1}
let rows = t
@deriving(Query.Table)
@name("things")
type thing = {
  @primary @autoIncrement @default(1) id: int,
  @autoIncrement count: int,
  @autoIncrement code: string,
  @defaultNow seen: int,
  @defaultNow left?: Date.t,
  @defaultNow @default(0) both: Date.t,
  @default(0) plain: Date.t,
  @onDelete(Cascade) loose: string,
  @references(user) @onDelete(SetNull) owner: string,
  @references(user) @onDelete(Delete) other: string,
  @references(user) @onDelete("cascade") third: string,
  @references(user) @onDelete(Query.Cascade) fourth: string,
}
"#
    ));
}

#[test]
fn table_index_errors_of_d185() {
    // T241 (D185): `@index([...])` and `@unique([...])` on the type name
    // fields of the table, each once, two or more, required in a unique
    // key; a column's name or a typo is not a field; `@index` on a key the
    // database indexes itself; names that are empty, too long for
    // Postgres, or the same twice; and arguments of the wrong kind or
    // number, also in the full form.
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table)
@name("members")
@index(["tenantId", "emial"])
@unique(["tenantId", "user_id"])
@unique(["tenantId", "nick"])
@index(["tenantId", "tenantId"])
@index(["tenantId"])
@unique([])
@index(["tenantId", "nick"], "")
@Query.Table.index(["nick", "tenantId"], "members_tenant_id_nick_idx_and_then_a_much_longer_tail_that_postgres_would_cut")
@index(["tenantId", "userId"], "by_user")
@unique(["tenantId", "userId"], "by_user")
type member = {
  @primary @uuid @index id: string,
  @unique @index email: string,
  tenantId: int,
  userId: int,
  nick?: string,
  @index("") a: int,
  @index("by_user") b: int,
}
@deriving(Query.Table)
@name("others")
@index("tenantId")
@unique(["a", 1])
@index(["a", "b"], "x", "y")
type other = {
  @index(["a"]) a: int,
  @Query.Table.index(1) b: int,
  @unique("c") c: int,
}
@deriving(Query.Table)
@name("long_names")
@index(["aVeryLongFieldNameForTheIndex", "anotherVeryLongFieldName"])
type long = {aVeryLongFieldNameForTheIndex: int, anotherVeryLongFieldName: int}
"#
    ));
}

#[test]
fn self_references_and_long_constraint_names_of_d189() {
    // T242 (D189 (b) and (c)): a table that references itself does so
    // through an optional field, or its first row could never be
    // inserted; and a constraint Hex names after the table and the column
    // (`<table>_pkey`, `_key`, `_fkey`, `_check`) is at most 63 bytes,
    // which Postgres keeps, as an index's name is.
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table)
@name("categories")
type category = {
  @primary id: int,
  @references(category) parentId: int,
  @references(category) @onDelete(SetNull) otherId?: int,
}
@deriving(Query.Table)
@name("nodes")
type node = {
  @primary id: int,
  @references(node) next: option<int>,
}
type level = Low | High
@deriving(Query.Table)
@name("a_table_whose_name_is_rather_long_for_the_constraints_made_of_it")
type long = {
  @primary id: int,
  @unique email: string,
  @references(category) categoryId?: int,
  level: level,
}
@deriving(Query.Table)
@name("tickets")
type ticket = {
  @primary id: int,
  @unique aVeryLongColumnNameThatMakesTheGeneratedConstraintTooLongForPostgres: int,
  @column("short") @unique another: int,
}
"#
    ));
}

#[test]
fn table_names_clash_and_old_spellings() {
    // T179: the names the derive adds clash like a derive's functions
    // (D152): a value above, or a type below; a short attribute that two
    // derives of the type have names both (D177); and the spelling before
    // D151 names the new one.
    insta::assert_snapshot!(dump(
        r#"let users = 1
@deriving(Query.Table)
@name("users")
type user = {@primary id: int}
type userInsert = {id: int}
@deriving(Query.Table, Json)
type note = {@default(0) n: int}
@deriving(table)
type old = {@table.primary id: int}
"#
    ));
}

#[test]
fn derive_names_are_resolved() {
    // A derive is a name looked for as any other (D151): a typo is not
    // found, with the near name; a trait or a module that declares no
    // derive is not one; and `@deriving` goes on a type, with names.
    insta::assert_snapshot!(dump(
        "trait Describe = {\n  let describe: self => string\n}\n\
         @deriving(Jsn)\ntype a = {x: int}\n\
         @deriving(Describe, Http, Eq, \"Json\")\ntype b = {x: int}\n\
         @deriving(Json)\nlet c = 1\n\
         @deriving\ntype d = {x: int}\n\
         type e = {@Jsn.key(\"y\") x: int, @Http.get w: int}\n\
         @Json.key(\"y\")\nlet f = 1\n"
    ));
}

#[test]
fn derives_on_one_type() {
    // D152: the derives of a type are in no order, on one line or more,
    // and each is checked on its own; a derive named twice, an attribute
    // without its derive or in the wrong place, and a derive with an
    // `impl` of the same trait by hand are errors.
    insta::assert_snapshot!(dump(
        "@deriving(Sql)\n@deriving(Json)\ntype a = {id: int}\n\
         let both = (v: a) => (Json.toJson(v), aToSql(v))\n\
         @deriving(Json, Sql)\ntype b = {id: int, tags: array<string>}\n\
         let one = (v: b) => Json.toJson(v)\n\
         @deriving(Json, Sql)\n@deriving(Json)\ntype c = {id: int}\n\
         @Sql.case(\"snake_case\")\n@deriving(Json)\ntype d = {@Json.key(\"y\") x: int, @Sql.column(\"z\") w: int}\n\
         @deriving(Json)\n@Json.key(\"t\")\ntype e = {@Json.case(\"snake_case\") x: int}\n\
         type dbError = Timeout\n\
         @deriving(From)\ntype appError = Db(dbError)\n\
         impl From<string> for appError = {\n  let from = _ => Db(Timeout)\n}\n"
    ));
}

#[test]
fn short_derive_attributes() {
    // D177 (T238): on a type with `@deriving(X)`, an attribute without a
    // dot is looked for among the attributes of the derives the type
    // names, and is the one derive's that has it: `@get` of `Http.Route`,
    // `@key` of `Json`, `@column` of `Sql`, `@short` of `Flag`. The full
    // form stays, and both mix on one type, also in the record of a
    // constructor.
    insta::assert_snapshot!(dump(
        r#"@deriving(Http.Route)
type route =
  | @get("/") Home
  | @get("/users/:id") User({id: int})
  | @Http.Route.post("/todos") AddTodo
  | @delete("/todos/:id") Remove({id: int})
@deriving(Json)
@case("snake_case")
type user = {
  userId: int,
  @key("full_name") name: string,
  @Json.skip password?: string,
  @default(false) admin: bool,
}
@deriving(Json)
type event = Signed({@key("who") user: string}) | Left
@deriving(Sql)
@case("snake_case")
type row = {id: int, @column("seen") lastSeen?: float, @Sql.column("n") name: string}
@deriving(Flag)
type options = {@short("p") @Flag.help("the port") port: int, @name("max-conn") maxConn: int}
@deriving(Json, Sql)
@Json.case("camelCase")
@Sql.case("snake_case")
type both = {@key("k") @column("c") value: int}
let link = Http.href(User({id: 3}))
let json = Json.toJson({userId: 1, name: "Ada", admin: true})
let sql = rowToSql({id: 1, name: "a"})
"#
    ));
}

#[test]
fn short_derive_attributes_errors() {
    // D177: a short attribute that two derives of the type have is
    // ambiguous and names both full forms; one that no derive of the type
    // has is an error naming the derive that has it, if one does; and a
    // short attribute is checked for its place and arguments as the full
    // form is. On other items it is no attribute at all.
    insta::assert_snapshot!(dump(
        r#"@deriving(Json, Sql)
@case("snake_case")
type a = {x: int}
@deriving(Json)
type b = {@column("c") x: int}
type c = {@key("k") x: int}
@case("snake_case")
type d = {x: int}
@deriving(Json)
type e = {@kye("k") x: int}
@deriving(Sql)
type f = {@foo x: int}
type g = {@foo x: int}
@deriving(Json)
@key("x")
type h = {x: int}
@deriving(Http.Route)
type route =
  | @get(path) Variable
  | @post Bare
  | @column("x") Wrong
@key("x")
let i = 1
let path = "/v"
"#
    ));
}

#[test]
fn language_decorators_win() {
    // D177 option (b): a derive has no attribute named like a decorator of
    // the language, so `@noShow`, `@noEq`, `@deriving` and the stdlib's
    // `@stores` and `@onTask` mean what they always do on a type with
    // derives, and in their wrong places are their own errors.
    insta::assert_snapshot!(dump(
        r#"@deriving(Json)
@noShow
type a = {x: int}
@deriving(Json, Flag)
type b = {@noEq x: int, @deriving(Json) y: int}
@deriving(Http.Route)
type route = | @noShow @get("/") Home
@deriving(Sql)
@stores(1)
@onTask(0)
type c = {x: int}
"#
    ));
}

#[test]
fn derived_function_names_clash() {
    // D152 point 6: while `Sql` writes functions by name, a value of the
    // same scope with one of those names is an error, before the type or
    // after it; one inside a function hides it as usual. `Json` writes
    // none since D329, so `userToJson` is a name like any other.
    insta::assert_snapshot!(dump(
        "let userFromSql = 1\n\
         @deriving(Json, Sql)\ntype user = {id: int}\n\
         let userToSql = 2\n\
         let userToJson = 4\n\
         let inner = () => {\n  let userFromSql = 3\n  userFromSql\n}\n"
    ));
}

/// The errors of `check_main` for a main file.
fn main_errors(text: &str) -> String {
    let file = SourceFile::new("main.hex", text);
    let parsed = parse(&file);
    let mut res = resolve(&parsed.module);
    let checked = check(&parsed.module, &mut res);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    check_main(&parsed.module, &res, &checked)
        .iter()
        .map(|d| d.render(&file))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn programs_need_main() {
    insta::assert_snapshot!(main_errors("let run = () => ()\n"));
    insta::assert_snapshot!(main_errors(
        "let main = (args: array<string>): result<unit, Error.t> => Ok()\n"
    ));
    insta::assert_snapshot!(main_errors("pub let main = (n: int) => n\n"));
    insta::assert_snapshot!(main_errors(
        "pub let main = (args: array<string>, flags: int): result<unit, Error.t> => Ok()\n"
    ));
    // Without annotations `main` is generic, and used at the runtime's types.
    for main in [
        "(args: array<string>) => Ok()",
        "_ => Ok()",
        "args => Error(args)",
        "_ => panic(\"no\")",
        "(_args: array<string>): result<unit, 'e> => Ok()",
    ] {
        assert_eq!(main_errors(&format!("pub let main = {main}\n")), "");
    }
    for main in [
        "args => args",
        "n => { let _ = n + n\n  Ok() }",
        "() => Ok()",
    ] {
        let errors = main_errors(&format!("pub let main = {main}\n"));
        assert!(errors.contains("`main` has the wrong type"), "{errors}");
    }
    insta::assert_snapshot!(main_errors(
        "let run = (_args: array<string>) => Ok()\npub let main = run\n"
    ));
    // The program shows the error, which not every type can be: `box<unit>`
    // for the second, whose `main` is generic.
    let boxes =
        "type box<'a> = Box('a)\nimpl Show for box<'a> where 'a: Num = { let show = _ => `box` }\n";
    for error in ["string", "'e"] {
        insta::assert_snapshot!(main_errors(&format!(
            "{boxes}pub let main = (_: array<string>): result<unit, box<{error}>> => Ok()\n"
        )));
    }
    let main = "pub let main = (_: array<string>): result<unit, box<int>> => Error(Box(1))";
    assert_eq!(main_errors(&format!("{boxes}{main}\n")), "");
    assert_eq!(
        main_errors(
            "type e = Bad\npub let main = (_args: array<string>): result<unit, e> => Error(Bad)\n"
        ),
        ""
    );
}

#[test]
fn shared_types_and_errors() {
    // T70 (reference §12, D56): the closure of `Shared.modify` is written at
    // the call and takes the value as `mut`; a `Shared` value has no Eq.
    // The closures of `update` and `modify` run on the spot, so they may
    // change a `let mut` (§5).
    insta::assert_snapshot!(dump(
        "type state = {mut count: int}\n\
         type holder = {hits: Shared.t<int>}\n\
         let make = () => Shared.make({count: 0})\n\
         let bump = (s: Shared.t<state>) => s->Shared.modify((mut v) => {\n  \
         v.count = v.count + 1\n  v.count\n})\n\
         let counted = (s: Shared.t<int>) => {\n  let mut seen = 0\n  \
         let n = s->Shared.update(n => {\n    seen = seen + 1\n    n + 1\n  })\n  \
         let _ = s->Shared.modify((mut v) => seen = v)\n  n + seen\n}\n\
         let inc = (v: state): state => {...v, count: v.count + 1}\n\
         let byValue = (s: Shared.t<state>) => s->Shared.modify(inc)\n\
         let notMut = (s: Shared.t<state>) => s->Shared.modify(v => v.count)\n\
         let parts = (s: Shared.t<(int, int)>) => s->Shared.modify((mut (a, b)) => a = b)\n\
         let same = (a: Shared.t<int>, b: Shared.t<int>) => a == b\n\
         let inRecord = (a: holder) => a < a\n"
    ));
}

#[test]
fn channel_types_and_errors() {
    // T71 (reference §12, D49): `bounded` gives a sender and a receiver,
    // `for x in rx` gets the values' type, and the ends have no Eq.
    insta::assert_snapshot!(dump(
        "type pipe = {tx: Channel.sender<string>}\n\
         let make = () => Channel.bounded(10)\n\
         let produce = (tx: Channel.sender<string>) => tx->Channel.send(\"hi\")\n\
         let consume = (rx: Channel.receiver<(int, string)>) => {\n  \
         let mut total = 0\n  for (n, _) in rx { total = total + n }\n  total\n}\n\
         let wrong = (tx: Channel.sender<int>) => tx->Channel.send(\"no\")\n\
         let same = (a: Channel.receiver<int>) => a == a\n\
         let inRecord = (p: pipe) => p == p\n\
         let overSender = (tx: Channel.sender<int>) => for x in tx { Console.log(x) }\n"
    ));
}

#[test]
fn log_time_duration_and_env_types() {
    // T72 (D49): the signatures, `~fields` left out or given, and times
    // compared; a field that is not a string is an error.
    insta::assert_snapshot!(dump(
        "let started = () => Time.now()\n\
         let took = (t: Time.t) => Time.since(t)\n\
         let late = (t: Time.t) => Time.now() < t\n\
         let limit = () => Duration.seconds(5) > Duration.milliseconds(10)\n\
         let home = () => Env.get(\"HOME\")\n\
         let plain = () => Log.info(\"ready\")\n\
         let fielded = () => Log.warn(\"slow\", ~fields=[(\"ms\", \"12\")])\n\
         let wrong = () => Log.error(\"bad\", ~fields=[(\"ms\", 12)])\n"
    ));
}

#[test]
fn router_types_and_kept_closures() {
    // T74 (D50): a router carries its handlers' error type; `~onError`
    // and the handlers are kept, so they may not change a `let mut`; the
    // handlers' error type must match `~onError`'s.
    insta::assert_snapshot!(keeps(
        "type error = Missing\n\
         let toResponse = (e: error): Http.response => Http.text(\"missing\", ~status=404)\n\
         let app = (): Http.router<error> =>\n  Http.router(~onError=toResponse)\n  \
         ->Http.use(Http.Middleware.logger)\n  ->Http.get(\"/\", _ => Error(Missing))\n\
         let counted = () => {\n  let mut n = 0\n  \
         let _ = Http.router(~onError=(e: error) => {\n    n = n + 1\n    \
         Http.text(\"x\")\n  })\n  n\n}\n\
         let mixed = () => Http.router(~onError=toResponse)->Http.get(\"/\", _ => Error(\"text\"))\n\
         let same = (r: Http.router<error>) => r == r\n"
    ));
}

#[test]
fn stream_feeds_run_on_a_task() {
    // T213 (D199): the `~feed` of `Http.stream`, `Http.sse` and
    // `Http.multipart` runs on a task of its own while the answer is
    // written, so it may not change a `let mut` of the handler; a feed
    // that only sends is fine.
    insta::assert_snapshot!(keeps(
        "let counted = (_req: Http.request): Http.response => {\n  let mut sent = 0\n  \
         let (tx, rx) = Channel.bounded(1)\n  \
         let res = Http.sse(rx, ~feed=() => {\n    sent = sent + 1\n    \
         tx->Channel.send(Http.Sse.message(`${sent}`))\n  })\n  res\n}\n\
         let sends = (_req: Http.request): Http.response => {\n  \
         let (tx, rx) = Channel.bounded(1)\n  \
         Http.multipart(rx, ~feed=() => tx->Channel.send(Http.text(\"hi\")))\n}\n"
    ));
}

#[test]
fn websocket_handlers_run_on_a_task() {
    // T214 (D200): the handler of `Http.WebSocket.upgrade` runs on the
    // connection's task once the answer has gone out, and the peer of
    // `Http.WebSocket.talk` on a task beside it, so neither may change a
    // `let mut` of the code around it; a handler that only uses its own
    // variables is fine.
    insta::assert_snapshot!(keeps(
        "let counted = (req: Http.request): Http.response => {\n  let mut seen = 0\n  \
         Http.WebSocket.upgrade(req, conn => {\n    seen = seen + 1\n    \
         Http.WebSocket.send(conn, Http.WebSocket.Text(`${seen}`))\n  })\n}\n\
         let talked = (res: Http.response): int => {\n  let mut got = 0\n  \
         Http.WebSocket.talk(res, conn => {\n    got = got + 1\n    \
         Http.WebSocket.receive(conn)\n  })\n  got\n}\n\
         let echoes = (req: Http.request): Http.response =>\n  \
         Http.WebSocket.upgrade(req, conn => {\n    let mut going = true\n    \
         while going {\n      switch Http.WebSocket.receive(conn) {\n      \
         | Some(m) => Http.WebSocket.send(conn, m)\n      | None => going = false\n      }\n    }\n  })\n"
    ));
}

#[test]
fn error_types_that_moved_to_their_modules() {
    // `fsError`, `flagError` and `httpError` were names of every file, with
    // their constructors; they are in `Fs`, `Flag` and `Http` now. The old
    // bare names say where they went, for a type, a constructor in a
    // pattern and one in an expression; the qualified names and `open`
    // work. A bare constructor in a pattern over a value of a known type
    // is found from that type (D331 (2) (i) (a), T430): `NotFound` under
    // `Fs.fsError` needs no `Fs.`; with no type, `NotFound` still says
    // where it went.
    insta::assert_snapshot!(dump(
        r#"let read = (path: string): result<string, fsError> => Fs.readText(path)
let untyped = e =>
  switch e {
  | NotFound(_) => 1
  | _ => 0
  }
let kind = (r: result<string, Fs.fsError>) =>
  switch r {
  | Ok(_) => "ok"
  | Error(NotFound(_)) => "missing"
  | Error(Fs.PermissionDenied(_)) => "locked"
  | Error(_) => "other"
  }
let parsed = (e: flagError) => `${e}`
let help = Help("usage")
let sent = (e: httpError) => `${e}`
let json = InvalidJson("x")
let opened = (e: Http.httpError) => {
  open Http
  switch e {
  | TimedOut => "slow"
  | _ => "other"
  }
}
let shown = `${Flag.MissingFlag("--port")}`
"#
    ));
}

#[test]
fn closure_hints_take_the_arguments_before_them() {
    // T75: in `router->Http.post(path, req => ...)` the closure's error type
    // is the router's, so its first `try` converts an `httpError` with From
    // rather than fixing the type to `httpError`.
    insta::assert_snapshot!(dump(
        "@deriving(From)\ntype error = BadJson(Http.httpError) | Missing(string)\n\
         let toResponse = (e: error): Http.response => Http.text(\"bad\", ~status=400)\n\
         let need = (s: string): result<string, error> => if s == \"\" { Error(Missing(s)) } else { Ok(s) }\n\
         let app = () =>\n  Http.router(~onError=toResponse)\n  \
         ->Http.post(\"/\", req => {\n    let body = try req->Http.Request.json\n    \
         let _ = try need(\"x\")\n    Ok(Http.json(body))\n  })\n"
    ));
}

#[test]
fn test_files_see_private_items_and_default_to_error_t() {
    // T76 (stdlib §7, D42): `calc.test.hex` is read with `calc.hex`, and
    // sees its private items; a test without an annotation returns
    // `Error.t`, so `try` converts any error; `tester` is not a test; a test
    // must take nothing.
    let mut loader = hex_types::MemoryLoader::default();
    loader.files.insert(
        "calc.hex".into(),
        "pub let add = (a: int, b: int): int => a + b\nlet secret = 2\n".into(),
    );
    loader.files.insert(
        "calc.test.hex".into(),
        "let testTwoErrors = () => {\n  let n = try Int.parse(\"x\")->Option.okOr(\"not a number\")\n  \
         let text = try Fs.readText(\"f\")\n  Test.equal(add(n, secret), String.length(text))\n  Ok()\n}\n\
         let testPlain = () => Test.equal(secret, 2)\n\
         let tester = (n: int) => n\n\
         let testBad = (n: int) => n\n"
            .into(),
    );
    let root = SourceFile::new("<tests>", "");
    let parsed = parse(&root);
    let mut res = hex_types::resolve_tests(&root, &mut loader, &[vec!["Calc".to_string()]]);
    let checked = check(&parsed.module, &mut res);
    let files: Vec<&SourceFile> = std::iter::once(&root)
        .chain(res.files.iter().map(|f| &f.file))
        .collect();
    let mut out = String::new();
    for id in &res.tests {
        let def = res.def(*id);
        let name = |id| {
            let def = res.def(id);
            match res.file_modules.get(def.file as usize) {
                Some(module) if !module.is_empty() => format!("{module}.{}", def.name),
                _ => def.name.clone(),
            }
        };
        let ty = hex_types::Printer::new(&name).print(&checked.def_types[id].ty);
        out.push_str(&format!("{}: {ty}\n", def.name));
    }
    for d in res.diagnostics.iter().chain(&checked.diagnostics) {
        out.push('\n');
        out.push_str(&d.render_files(&files));
    }
    insta::assert_snapshot!(out);
}

#[test]
fn record_hints_take_the_arguments_before_them() {
    // T80: `out->Array.push({...})` knows the record from `out`, even when
    // another record type has the same fields.
    insta::assert_snapshot!(dump(
        "type a = {id: int, name: string}\n\
         type b = {id: int, name: string}\n\
         let fill = (): array<b> => {\n  let mut out: array<b> = []\n  \
         out->Array.push({id: 1, name: \"x\"})\n  out\n}\n"
    ));
}

#[test]
fn crypto_signatures_with_short_names() {
    // T121 (D95, D96): `Crypto` with short names; keys are their own types,
    // so a public key cannot sign, and `open` gives a `result`.
    insta::assert_snapshot!(dump(
        r#"let digest = Crypto.sha256
let mac = Crypto.hmacSha512
let derived = Crypto.pbkdf2Sha256(Bytes.alloc(1), Bytes.alloc(1), ~iterations=1, ~length=32)
let n = Crypto.randomInt(0, 6)
let id = Crypto.uuid()
let same = Crypto.equal
let k = Crypto.generateKey()
let sealed = Crypto.seal(k, Bytes.alloc(1))
let opened = Crypto.unseal(k, sealed, ~additionalData=Bytes.alloc(0))
let pair = Crypto.ed25519KeyPair()
let signature = Crypto.sign(pair.privateKey, Bytes.alloc(1))
let ok = Crypto.verify(pair.publicKey, Bytes.alloc(1), signature)
let seeded = Crypto.withSeed(1, () => Crypto.randomBytes(4))
let wrong = Crypto.sign(pair.publicKey, Bytes.alloc(1))
"#
    ));
}

#[test]
fn jwt_and_p256_signatures() {
    // D370: a P-256 key is another type than an Ed25519 key, so neither
    // goes where the other is asked for.
    insta::assert_snapshot!(dump(
        r#"let pair = Crypto.P256.keyPair()
let signature = Crypto.P256.sign(pair.privateKey, Bytes.alloc(1))
let ok = Crypto.P256.verify(pair.publicKey, Bytes.alloc(1), signature)
let der = Crypto.P256.verifyDer
let rsa = Crypto.Rsa.publicKey(~n=Bytes.alloc(256), ~e=Bytes.alloc(3))
let keys = Jwt.keySet([("k", Jwt.VerifyEs256(pair.publicKey))])
let parse = Jwt.parseKeySet
let publish = Jwt.keySetToJson
let read = (t: string): result<Json.t, Jwt.jwtError> => Jwt.verify(t, ~keys, ~issuer="i", ~audience="a")
let wrong = Crypto.sign(pair.privateKey, Bytes.alloc(1))
let swapped = Jwt.SignEdDsa(pair.privateKey)
let forgotten = (t: string): result<Json.t, Jwt.jwtError> => Jwt.verify(t, ~keys, ~issuer="i")
"#
    ));
}

#[test]
fn tls_signatures_like_node() {
    // T122 (D95): `Tls` like Node's `tls`, with labeled options; a
    // `Tls.socket` has the reads and writes of `Net.Socket`, with
    // `tlsError`, and `~socket` takes a `Net.socket`.
    insta::assert_snapshot!(dump(
        r#"let opened = Tls.connect(~host="localhost", ~port=443, ~alpnProtocols=["h2"])
let upgrade = (s: Net.socket) => Tls.connect(~host="db", ~port=5432, ~socket=s, ~rejectUnauthorized=false)
let read = Tls.Socket.read
let write = Tls.Socket.write
let chosen = (s: Tls.socket) => s->Tls.Socket.alpnProtocol
let certificate = (s: Tls.socket) => s->Tls.Socket.getPeerCertificate
let context = Tls.createSecureContext(~key="", ~cert="")
let files = Tls.fromFiles("cert.pem", "key.pem")
let message = Tls.message
let wrong = Tls.connect(~host="localhost", ~port=443, ~socket="x")
"#
    ));
}

#[test]
fn html_is_typed() {
    // T128 (stdlib §5, D101, D104): elements take attributes and children,
    // or only attributes; `open Html` brings the attributes.
    insta::assert_snapshot!(dump(
        r##"open Html
let page = div([class("x"), id("y")], [text("hi"), br([]), raw("<b>")])
let field = input([name("q"), type_("search"), required(true)])
let heading = Html.title([Attr.title("t")], [])
let menu = div([Attr.custom("x-data", "{ open: false }"), Attr.flag("x-cloak", true)], [])
let rendered = Html.toString(page)
let same = page == div([], [])
let wrongChild = div([], [class("x")])
"##
    ));
}

#[test]
fn html_css_is_typed() {
    // T257 (stdlib §5, D274-D277): `Html.Css.t` is a record whose fields
    // are optional. A misspelled property is an unknown field whose help
    // names the one meant; a value of another property's type, or a
    // string where a typed value goes, is a mismatch that names the
    // types, nested modules included. A selector given as a string still
    // gets the typed form.
    insta::assert_snapshot!(dump(
        r##"let a = Html.css({dispaly: Html.Css.Display.Flex})
let b = Html.css({backgroundColour: Html.Css.Hex("fff")})
let c = Html.css({padding: Html.Css.Display.Flex})
let d = Html.css({color: "red"})
let e = Html.css({justifyContent: Html.Css.Align.Center})
let f = Html.Css.rule(".done", Html.Css.empty)
let g = Html.Css.rule(Html.Css.Selector.Li->Html.Css.Selector.dot("done"), {display: Html.Css.Display.None})
"##
    ));
}

#[test]
fn sql_deriving_checks_its_columns() {
    // T132 (D115): `@deriving(Sql)` gives a record `toSql` and `fromSql`;
    // a field that cannot be a column, a variant, an unknown attribute, an
    // attribute without the derive, and `Sql.rows` on a type without it or
    // a type not known yet are errors, as are two fields with one column.
    insta::assert_snapshot!(dump(
        r#"type status = Active | Deleted
type shape = Circle(float) | Square(float)

@deriving(Sql)
@Sql.case("snake_case")
type user = {id: int, fullName: string, status: status, @Sql.column("seen") lastSeen?: float}

let write = userToSql
let read = userFromSql
let all = (rs: Sql.resultSet): result<array<user>, Sql.sqlError> => rs->Sql.rows

@deriving(Sql)
type bad = {tags: array<string>, shape: shape, @Sql.colum("x") n: int, @Sql.column(3) m: int}

@deriving(Sql)
type kind = A | B

type plain = {id: int, @Sql.column("x") y: int}

let noDerive = (rs: Sql.resultSet): result<array<plain>, Sql.sqlError> => rs->Sql.rows
let unknown = (rs: Sql.resultSet) => rs->Sql.rows
let asValue = Sql.rows

@deriving(Sql)
@Sql.case("snake_case")
type twice = {userId: int, user_id: int, @Sql.column("user_id") third: int}
"#
    ));
}

#[test]
fn sql_signatures_like_turso() {
    // T131 (D95, D115): `Sql` shaped like Turso's client, over a record of
    // a driver's functions; values and errors as variants.
    insta::assert_snapshot!(dump(
        r#"let run = (db: Sql.t<'d>) => db->Sql.execute("select * from t where id = ?", [Sql.Int(1)])
let named = (db: Sql.t<'d>) => db->Sql.execute("insert into t values (:name)", [], ~named=[("name", Sql.Text("a"))])
let many = Sql.executeMultiple
let all = (db: Sql.t<'d>) => db->Sql.batch([Sql.statement("delete from t"), Sql.statement("insert into t values (?)", ~args=[Sql.Null])])
let tx = (db: Sql.t<'d>) => db->Sql.transaction(tx => tx->Sql.execute("select 1", []))
let cell = Sql.get
let pool = Sql.Pool.make(~max=4, () => Ok(1))
let used = pool->Sql.Pool.use(n => Ok(n + 1))
let kind = (e: Sql.sqlError) =>
  switch e {
  | Sql.Database({code, message: _}) => code
  | _ => "other"
  }
let wrong = (db: Sql.t<'d>) => db->Sql.execute("select 1", [1])
"#
    ));
}

#[test]
fn the_driver_opens_the_database() {
    // T226 (D140): `Postgres.connect` and `Sqlite.connect` give a
    // `Sql.t<'d>` with the driver's dialect, which `Sql` takes whatever it
    // is. A function for one driver does not take another's database;
    // `Sql.connect` and `.Driver` are gone, and say what to write.
    insta::assert_snapshot!(dump(
        r#"let count = (db: Sql.t<'d>) => db->Sql.execute("select count(*) from t", [])
let listen = (db: Postgres.t, channel: string) => db->Sql.executeMultiple(`listen ${channel}`)

let both = (): result<unit, Sql.sqlError> => {
  let pg = try Postgres.connect("postgres://localhost/app")
  let lite = try Sqlite.connect("sqlite:cache.db")
  let _ = try count(pg)
  let _ = try count(lite)
  try listen(pg, "jobs")
  listen(lite, "jobs")
}

let old = Sql.connect("sqlite:app.db")
let older = Postgres.Driver.connect("postgres://localhost/app")
let oldest = Sqlite.Driver.connect("sqlite:app.db")
let bare = (db: Sql.t) => db->Sql.close
"#
    ));
}

#[test]
fn fetch_signatures_like_whatwg() {
    // T124, T125 (D95, D100): `Http.fetch` like WHATWG's `fetch`, with one
    // `Http.Response.t` for the server, the client and mocks; `httpError`
    // has the client's errors, with `Net` and `Tls` errors inside.
    insta::assert_snapshot!(dump(
        r#"let got = Http.fetch("https://hex.sh", ~method="POST", ~body=Http.Json(Json.int(1)), ~redirect=Http.Redirect.Manual, ~timeout=Duration.seconds(5))
let ok = Http.Response.ok
let text = Http.Response.text
let json = Http.Response.json
let raw = Http.Response.bytes
let header = (r: Http.Response.t) => r.headers->Http.Headers.get("content-type")
let entries = Http.Headers.entries
let made = Http.Headers.fromArray([("a", "1")])
let mocked = Http.withMock([("https://hex.sh/", Http.text("ok"))], () => 1)
let kind = (e: Http.httpError) =>
  switch e {
  | Http.Network(n) => Net.code(n)
  | Http.Tls(t) => Tls.message(t)
  | Http.TimedOut => "timeout"
  | _ => "other"
  }
let wrong = Http.fetch("https://hex.sh", ~body="text")
"#
    ));
}

#[test]
fn iter_is_lazy_and_opaque() {
    // T156 (D157): the types of a chain; a stage keeps its closure for
    // later, so it cannot change a `let mut`, while `Iter.forEach` and
    // `Iter.reduce` run theirs on the spot; and an iterator is opaque, so
    // a program cannot call one.
    insta::assert_snapshot!(keeps(
        "let chain = (xs: array<int>) => Iter.fromArray(xs)->Iter.map(x => `${x}`)->Iter.enumerate\n\
         let first = (m: Map.t<string, int>) => Iter.fromMap(m)->Iter.find(((_, v)) => v > 1)\n\
         let total = (it: Iter.t<int>) => {\n  let mut sum = 0\n  \
         it->Iter.forEach(x => sum = sum + x)\n  \
         for x in it { sum = sum + x }\n  sum\n}\n\
         let counted = (it: Iter.t<int>) => {\n  let mut seen = 0\n  \
         let more = it->Iter.map(x => {\n    seen = seen + 1\n    x\n  })\n  \
         let kept = more->Iter.filter(x => {\n    seen = seen + 1\n    x > 0\n  })\n  \
         (kept->Iter.toArray, seen)\n}\n\
         let called = (it: Iter.t<int>) => it(x => x > 0)\n"
    ));
}

#[test]
fn schema_errors_of_t183() {
    // T183 (D140 point 6): a schema is the whole value of a `let` at the
    // top of a module, with a literal name of lowercase letters, digits,
    // `-` and `_`, used once in a package, and its tables written out,
    // each once, with names of their own and indexes of names of their
    // own. A nested module's `let` is at the top of a module too.
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table)
@name("users")
@index(["name", "age"], "by_name")
type user = {@primary id: int, name: string, age: int}
module People = {
  @deriving(Query.Table)
  @name("users")
  type person = {@primary id: int}
}
@deriving(Query.Table)
@name("posts")
@index(["title", "id"], "by_name")
type post = {@primary id: int, title: string}
pub let main = Postgres.schema("main", [users])
let again = Sqlite.schema("main", [posts])
let named = "x"
let byName = Postgres.schema(named, [users])
let badName = Postgres.schema("Main Db", [users])
let empty = Postgres.schema("empty", [])
let listed = [users]
let notWritten = Postgres.schema("listed", listed)
let twice = Postgres.schema("twice", [users, users])
let sameName = Postgres.schema("same", [users, People.users])
let sameIndex = Postgres.schema("indexes", [users, posts])
let notTable = Postgres.schema("other", [users->Query.take(1)])
let inside = () => Postgres.schema("inside", [users])
let part = (Postgres.schema("part", [users]), 1)
module Inner = {
  let schema = Sqlite.schema("inner", [posts])
}
"#
    ));
}

#[test]
fn a_schemas_names_are_its_own_in_the_database() {
    // Postgres names a constraint after its table and column, so two of
    // them, or one and an index or a table, may have one name: it then
    // gives the second another, which a migration would not find. SQLite
    // names no constraint, and takes `Total` and `total` for one name. A
    // name that the database or `hex db` has already is refused too.
    let tables = r#"@deriving(Query.Table) @name("a") @unique(["b", "c"])
type a = {@primary id: int, @unique b_c: string, b: int, c: int}
type kind = On | Off
@deriving(Query.Table) @name("b")
type b = {@primary id: int, @references(d) c_d?: int, e_f: kind, @unique g_h: int}
@deriving(Query.Table) @name("b_c")
type bc = {@primary id: int, @references(d) d?: int}
@deriving(Query.Table) @name("b_e")
type be = {@primary id: int, f: kind}
@deriving(Query.Table) @name("b_g")
type bg = {@primary id: int, @unique h: int}
@deriving(Query.Table) @name("d")
type d = {@primary @autoIncrement id: int, @index("d_pkey") n: int}
@deriving(Query.Table) @name("d_id_seq")
type seq = {@primary @unique id: int}
@deriving(Query.Table) @name("totals")
type total = {@primary id: int, total: int, @column("Total") all: int, @index("d") xmin: int}
@deriving(Query.Table) @name("hex_push")
type push = {@primary id: int, @index("sqlite_n") n: int}
"#;
    let list = "[a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push]";
    insta::assert_snapshot!(dump(&format!(
        "{tables}let schema = Postgres.schema(\"main\", {list})\n"
    )), @r#"
schema: Query.schema<Postgres.dialect>

error: the name "xmin" of a column is Postgres's own
  --> test.hex:20:73
   |
20 | let schema = Postgres.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                                                         ^^^^^^ this table
   |
   = help: give the column another with `@column("...")`

error: the name "hex_push" of a table is `hex db`'s own
  --> test.hex:20:81
   |
20 | let schema = Postgres.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                                                                 ^^^^^^^^ this table
   |
   = help: give the table another with `@name("...")`

error: the unique constraint of `b_c` in "a" and an index in "a" are both named "a_b_c_key"
  --> test.hex:20:39
   |
20 | let schema = Postgres.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                       ^ in this table
   |
   = help: the database makes this name from the table and the column: write another for the index, as the last argument of `@index` or `@unique`

error: the reference of `d` in "b_c" and the reference of `c_d` in "b" are both named "b_c_d_fkey"
  --> test.hex:20:45
   |
20 | let schema = Postgres.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                          - the first
   |                                             ^^^ in this table
   |
   = help: Postgres makes this name from the table and the column: name one of the tables with `@name("...")`, or one of the columns with `@column("...")`

error: the check of `f` in "b_e" and the check of `e_f` in "b" are both named "b_e_f_check"
  --> test.hex:20:50
   |
20 | let schema = Postgres.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                          - the first
   |                                                  ^^^ in this table
   |
   = help: Postgres makes this name from the table and the column: name one of the tables with `@name("...")`, or one of the columns with `@column("...")`

error: the unique constraint of `h` in "b_g" and the unique constraint of `g_h` in "b" are both named "b_g_h_key"
  --> test.hex:20:55
   |
20 | let schema = Postgres.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                          - the first
   |                                                       ^^^ in this table
   |
   = help: Postgres makes this name from the table and the column: name one of the tables with `@name("...")`, or one of the columns with `@column("...")`

error: the counter of `id` in "d" has the name of a table, "d_id_seq"
  --> test.hex:20:60
   |
20 | let schema = Postgres.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                                            ^ in this table
   |                                                               -------- the first
   |
   = help: Postgres makes this name from the table and the column: name one of the tables with `@name("...")`, or one of the columns with `@column("...")`

error: the primary key in "d" and an index in "d" are both named "d_pkey"
  --> test.hex:20:60
   |
20 | let schema = Postgres.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                                            ^ in this table
   |
   = help: the database makes this name from the table and the column: write another for the index, as the last argument of `@index` or `@unique`

error: an index in "totals" has the name of a table, "d"
  --> test.hex:20:73
   |
20 | let schema = Postgres.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                                            - the first
   |                                                                         ^^^^^^ an index of this table
   |
   = help: an index's name is used once in a database: write another as the last argument of `@index` or `@unique`
"#);
    insta::assert_snapshot!(dump(&format!(
        "{tables}let schema = Sqlite.schema(\"main\", {list})\n"
    )), @r#"
schema: Query.schema<Sqlite.dialect>

error: `total` and `all` of "totals" are one column in SQLite
  --> test.hex:20:71
   |
20 | let schema = Sqlite.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                                                       ^^^^^^ "total" and "Total"
   |
   = help: name one of them with `@column("...")`

error: the name "hex_push" of a table is `hex db`'s own
  --> test.hex:20:79
   |
20 | let schema = Sqlite.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                                                               ^^^^^^^^ this table
   |
   = help: give the table another with `@name("...")`

error: the name "sqlite_n" of an index is SQLite's own
  --> test.hex:20:79
   |
20 | let schema = Sqlite.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                                                               ^^^^^^^^ this table
   |
   = help: write another as the last argument of `@index` or `@unique`

error: an index in "totals" has the name of a table, "d"
  --> test.hex:20:71
   |
20 | let schema = Sqlite.schema("main", [a, b, b_c, b_e, b_g, d, d_id_seq, totals, hex_push])
   |                                                          - the first
   |                                                                       ^^^^^^ an index of this table
   |
   = help: an index's name is used once in a database: write another as the last argument of `@index` or `@unique`
"#);
}

#[test]
fn a_schema_migrates_a_database_of_its_dialect() {
    // T228 (D140 point 8): `Query.migrate` takes a database and a schema
    // of one dialect, so a Postgres schema with a `Sqlite.t` is an error.
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table)
@name("projects")
type project = {@primary id: int, title: string}
let schema = Postgres.schema("tenant", [projects])
let lite = (db: Sqlite.t) => db->Query.migrate(schema)
let pg = (db: Postgres.t) => db->Query.migrate(schema)
let any = (db: Sql.t<'d>) => db->Query.migrate(schema)
"#
    ));
}

#[test]
fn turso_is_a_package() {
    // D371: a program written when it was built in is told how to add it.
    insta::assert_snapshot!(dump("let db = Turso.connect(\"file:app.db\")\n"));
}

#[test]
fn reference_cycles_of_d186() {
    // T183 (D186): `@references` names a table declared below it in the
    // same file, and each cycle of references between tables needs an
    // optional field; a table that references itself is no such cycle, and
    // needs an optional field too (D189, T242). A variant declared between
    // the two tables is read as usual.
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table)
@name("users")
type user = {
  @primary id: int,
  @references(team) teamId: int,
  @references(user) mentor?: int,
}
type state = Open | Closed
@deriving(Query.Table)
@name("teams")
type team = {
  @primary id: int,
  @references(user) ownerId: int,
  state: state,
}
@deriving(Query.Table)
@name("a")
type a = {@primary id: int, @references(b) bId?: int}
@deriving(Query.Table)
@name("b")
type b = {@primary id: string, @references(c) cId: int}
@deriving(Query.Table)
@name("c")
type c = {@primary id: int, @references(a) aId: int, @references(d) dId: int}
@deriving(Query.Table)
@name("d")
type d = {@primary id: int, @references(c) cId: int}
@deriving(Query.Table)
@name("later")
type later = {@primary id: int, @references(plain) p: int, @references(missing) m: int}
type plain = {id: int}
"#
    ));
}

// B8: `for` loops over a `Map` (its `(key, value)` pairs) and a `Set` (its
// values), through their `impl Iterable`; the element types are inferred.
#[test]
fn for_over_maps_and_sets() {
    insta::assert_snapshot!(dump(
        "let keys = (m: Map.t<string, int>) => {\n  let mut out = []\n  for (k, _) in m { out->Array.push(k) }\n  out\n}\n\
         let total = (m: Map.t<string, int>) => {\n  let mut n = 0\n  for pair in m {\n    let (_, v) = pair\n    n = n + v\n  }\n  n\n}\n\
         let first = (s: Set.t<float>) => {\n  for x in s { return Some(x) }\n  None\n}\n\
         let wrong = (s: Set.t<string>) => {\n  for x in s { let _: int = x }\n}\n\
         let alsoWrong = (m: Map.t<string, int>) => {\n  for (k, v) in m { let _: string = v }\n}\n"
    ));
}

// B9 (D209): every number type has a JSON form; `@Json.string` takes any
// of them, and `@Json.default` a literal with the field's suffix.
#[test]
fn json_numbers() {
    insta::assert_snapshot!(dump(
        "@deriving(Json)\n\
         type nums = {a: i8, b: i16, c: i32, d: i64, e: i128, f: u8, g: u16, h: u32, i: u64, \
         j: u128, k: f32, l: array<u16>, m?: i64, n: option<f32>, @Json.string o: u32, \
         @Json.string p: f32, @Json.default(-1i8) q: i8, @Json.default(2.5f32) r: f32, \
         @Json.default(255u8) s: u8}\n\
         let write = (v: nums) => Json.toJson(v)\n\
         let read = (j: Json.t): result<nums, Json.decodeError> => Json.fromJson(j)\n"
    ));
}

#[test]
fn derives_written_in_hex_are_declared() {
    // T406 (D329): a `derive` for a trait of the same module is found by
    // `@deriving(Trait)`; one block per shape, `where` names `'field`
    // only, and the trait must exist.
    insta::assert_snapshot!(dump(
        "pub trait Encode = {\n  let encode: self => string\n}\n\
         pub derive Encode for record where 'field: Encode = {\n  let encode = _ => \"\"\n}\n\
         derive Encode for record = {\n  let encode = _ => \"\"\n}\n\
         derive Encode for variant where 'a: Show = {\n  let encode = _ => \"\"\n}\n\
         derive Missing for record = {}\n\
         @deriving(Encode)\ntype user = {id: int}\n"
    ));
}

#[test]
fn derive_code_is_checked_once() {
    // T407 (D329): a derive's code is checked where it is written, with
    // `self` and `'field` abstract: no field of `self` by name, a field's
    // value only through the traits of `where`, no `'field` leaving the
    // function, which is written in place; and the intrinsics only in a
    // derive.
    insta::assert_snapshot!(dump(
        "pub trait Encode = {\n  let encode: self => Json.t\n}\n\
         pub derive Encode for record where 'field: Encode = {\n\
         \x20 let encode = value => {\n\
         \x20   let _ = value.id\n\
         \x20   let _ = Fields.map(value, f => f.value + 1)\n\
         \x20   let _ = Fields.map(value, f => f.value)\n\
         \x20   let g = f => Json.null\n\
         \x20   let _ = Fields.map(value, g)\n\
         \x20   let _ = Fields.map(value, f => (f.name, Encode.encode(f.value)))\n\
         \x20   Json.null\n\
         \x20 }\n\
         \x20 let extra = 1\n\
         }\n\
         pub trait Two = {\n  let one: self => int\n  let two: self => int\n}\n\
         derive Two for record = {\n  let one = _ => Fields.list(f => f.index)->Array.length\n}\n\
         let outside = (x: int) => Fields.list(f => 1)\n"
    ));
}

#[test]
fn an_attribute_asks_for_its_own_traits() {
    // The help said to write the `where` where it was.
    insta::assert_snapshot!(dump(
        "pub trait Size = {\n  let size: self => int\n}\n\
         pub derive Size for record where 'field: Size = {\n\
         \x20 @attribute(Field)\n\
         \x20 let weigh = (x: 'field) => Size.size(x)\n\
         \x20 @attribute(Field)\n\
         \x20 let twice = (x: 'field) => x + x\n\
         \x20 @attribute(Field)\n\
         \x20 let right = (x: 'field): int where 'field: Size => Size.size(x)\n\
         \x20 let size = value => Fields.fold(value, 0, (n, f) => n + Size.size(f.value))\n\
         }\n"
    ), @r#"
error: `'field` might not implement `Size`
 --> test.hex:6:40
  |
6 |   let weigh = (x: 'field) => Size.size(x)
  |                              --------- the parameter's type comes from here
  |                                        ^ expected a type that implements `Size`, found `'field`
  |
  = help: add `where 'field: Size` to the attribute itself, after the type it returns, as in `(x: 'field): int where 'field: Size => ...`: the `where` of the derive is not the attribute's

error: cannot use `+` on `'field`
 --> test.hex:8:30
  |
8 |   let twice = (x: 'field) => x + x
  |                              ^ `'field` might not implement `Num`
  |                                - `+` needs `Num`
  |
  = help: add `where 'field: Num` to the attribute itself, after the type it returns, as in `(x: 'field): int where 'field: Num => ...`: the `where` of the derive is not the attribute's
"#);
}

#[test]
fn an_impl_that_asks_for_itself_without_end() {
    // `box<'a>` has `Tag` only as `box<box<'b>>`, whose `'b` needs it, and
    // `'a`, a `box<'b>`, needs it too: the compiler overflowed its stack.
    insta::assert_snapshot!(dump(
        "type box<'a> = Box('a)\n\
         trait Tag = { let tag: self => string }\n\
         impl Tag for int = { let tag = _ => \"int\" }\n\
         impl Tag for box<box<'a>> where 'a: Tag = { let tag = _ => \"nested\" }\n\
         let g = x => `${Tag.tag(x)} ${Tag.tag(Box(x))}`\n"
    ), @r#"
g: _ => string

error: `box<'a>` does not implement `Tag`
 --> test.hex:5:39
  |
5 | let g = x => `${Tag.tag(x)} ${Tag.tag(Box(x))}`
  |                               ------- the parameter's type comes from here
  |                                       ^^^^^^ this needs `box<'a>` to implement `Tag`
  |
  = help: write `impl Tag for box<'a> = { ... }` next to `Tag` or to the type

error: cannot tell which type this is
 --> test.hex:5:21
  |
5 | let g = x => `${Tag.tag(x)} ${Tag.tag(Box(x))}`
  |                     ^^^ this needs a type that implements `Tag`, but nothing says which
  |
  = help: add a type annotation, such as `(a: int)` or `let x: float = ...`
"#);
}

#[test]
fn what_walks_the_fields_is_called() {
    // As a value it passed the check, and the compiler then said that it
    // could not compile it yet.
    insta::assert_snapshot!(dump(
        "pub trait Encode = {\n  let encode: self => Json.t\n}\n\
         pub derive Encode for record = {\n\
         \x20 let encode = value => {\n\
         \x20   let map = Fields.map\n\
         \x20   let _ = Fields.map(_, f => f.name)\n\
         \x20   let _ = value->Fields.map\n\
         \x20   Json.null\n\
         \x20 }\n\
         }\n\
         let outside = () => {\n  Constructors.match\n  Ok()\n}\n"
    ));
}

#[test]
fn derive_code_for_variants_is_checked_once() {
    // T408 (D329): `Constructors` only in a derive for a variant, whose
    // fields are those of a constructor `c`: `Fields` reads the `c` of a
    // function given to `Constructors` with no other function between,
    // and only `match` has a value; `self.name` is the only property of
    // `self`, and only in a derive.
    insta::assert_snapshot!(dump(
        "pub trait Encode = {\n  let encode: self => Json.t\n}\n\
         pub derive Encode for record = {\n\
         \x20 let encode = value => Constructors.match(value, c => Json.null)\n\
         }\n\
         pub derive Encode for variant = {\n\
         \x20 let encode = value => {\n\
         \x20   let _ = Fields.map(value, f => f.name)\n\
         \x20   let _ = Constructors.match(value, c => [1]->Array.map(_ => Fields.list(c, f => f.name)))\n\
         \x20   let _ = Constructors.find(\"Dot\", c => Fields.map(c, f => f.name))\n\
         \x20   let _ = Constructors.find(1, c => c.name)\n\
         \x20   let _ = value.radius\n\
         \x20   let _ = self.size\n\
         \x20   let _ = Constructors.match(value, c => (c.name, c.index, Fields.list(c, f => f.name)))\n\
         \x20   Json.string(self.name)\n\
         \x20 }\n\
         }\n\
         let outside = (x: int) => self.name\n"
    ));
}

#[test]
fn variants_that_ask_for_a_derive_are_checked_at_their_payloads() {
    // T408: each value of each constructor has what the derive's `where`
    // asks, and the error points at it: a value by position at its type,
    // a field of an inline record at the field.
    insta::assert_snapshot!(dump(
        "pub trait Encode = {\n  let encode: self => Json.t\n}\n\
         impl Encode for int = {\n  let encode = n => Json.int(n)\n}\n\
         pub derive Encode for variant where 'field: Encode = {\n\
         \x20 let encode = value =>\n\
         \x20   Constructors.match(value, c => Json.array(Fields.map(c, f => Encode.encode(f.value)), x => x))\n\
         }\n\
         type secret = Secret(string)\n\
         @deriving(Encode)\ntype shape = Dot | Circle(int, secret) | Label({text: string})\n\
         @deriving(Encode)\ntype ok = Num(int) | None2\n\
         @deriving(Encode)\ntype user = {id: int}\n"
    ));
}

#[test]
fn values_needs_the_derive_on_every_type_inside() {
    // FV8, D267 (ah): `@deriving(Values)` of the core module `Values` is
    // written on every type inside the one listed; a type inside without
    // it is an error at the payload that holds it.
    insta::assert_snapshot!(dump(
        "type actor = Customer(int) | Agent\n\
         @deriving(Values)\ntype action = Answer(actor) | Close\n\
         let all: array<action> = Values.all(~ints=[1, 2])\n"
    ));
}

#[test]
fn doc_of_needs_the_derive_on_a_variant() {
    // FV13b, D267 (j), (aq): `Doc.of` reads the doc comment of a constructor of
    // a type with `@deriving(Doc)`; a record, or a variant without the
    // derive, is an error where it is given, and so is the derive on a
    // record.
    insta::assert_snapshot!(dump(
        "type point = {x: int}\n\
         type status = /** Open. */ Open | Closed\n\
         @deriving(Doc)\ntype pair = {a: int}\n\
         let a = Doc.of({x: 1})\n\
         let b = Doc.of(Open)\n"
    ));
}

#[test]
fn values_names_its_derive_for_a_type_without_it() {
    // `Values.all` on a type without `@deriving(Values)` names the trait
    // by its path and the derive as `@deriving` names it, the module
    // `Values` (`Resolution::derive_name`).
    insta::assert_snapshot!(dump(
        "type actor = Customer | Agent\n\
         let all: array<actor> = Values.all()\n"
    ));
}

#[test]
fn symmetry_needs_the_derive_on_every_type_inside() {
    // FV16b, D267 (am): `@deriving(Symmetry)` of the core module `Symmetry`
    // is written on every type inside a state; a type inside without it is
    // an error at the field that holds it, and so is a state type without
    // it given to `Symmetry.key`.
    insta::assert_snapshot!(dump(
        "type member = M1 | M2\n\
         @deriving(Symmetry)\ntype t = {who: member, held: Map.t<member, int>}\n\
         type bare = {count: int}\n\
         let key: bare => bare = Symmetry.key([])\n"
    ));
}

#[test]
fn each_type_of_a_type_rec_has_its_own_derives() {
    // R25 (D368): the decorators above `type rec` are the first type's,
    // and those after `and` the next one's, for a derive written in Hex
    // and one of the compiler alike. `c` asks for nothing, so `a`, whose
    // field holds a `c`, has no `Encode`.
    insta::assert_snapshot!(dump(
        "pub trait Encode = {\n  let encode: self => Json.t\n}\n\
         impl Encode for int = {\n  let encode = n => Json.int(n)\n}\n\
         impl Encode for array<'a> where 'a: Encode = {\n  let encode = xs => Json.array(xs, Encode.encode)\n}\n\
         pub derive Encode for record where 'field: Encode = {\n\
         \x20 let encode = value =>\n\
         \x20   Json.object(Fields.map(value, f => (f.name, Encode.encode(f.value))))\n\
         }\n\
         @deriving(Encode, Json)\ntype rec a = {n: int, bs: array<b>}\n\
         and @deriving(Encode, Json) b = {xs: array<a>}\n\
         @deriving(Encode)\ntype rec x = {n: int, cs: array<c>}\n\
         and @noShow c = {xs: array<x>}\n\
         let ok = (v: a, w: b) => (Encode.encode(v), Json.toJson(v), Encode.encode(w))\n\
         let shown = (v: c) => Show.show(v)\n"
    ));
}

#[test]
fn unit_arrow_is_a_function_of_one_argument() {
    // R26 (D368): `unit => t`, as ReScript writes a function without
    // arguments, is one of one argument in Hex; the mismatch with `() =>
    // t` and the call without arguments say how to write it.
    insta::assert_snapshot!(dump(
        "pub trait Zero = {\n  let zero: unit => self\n}\n\
         impl Zero for int = {\n  let zero = () => 0\n}\n\
         let make: unit => int = () => 1\n\
         let z = (): int => Zero.zero()\n\
         let fine: () => int = () => 2\n"
    ));
}

#[test]
fn types_that_ask_for_a_derive_are_checked_at_their_fields() {
    // T407 (D329): each field of a type that asks for a derive written in
    // Hex has what the derive's `where` asks, and the error points at the
    // field; an alias and a shape without a block are errors at the type.
    insta::assert_snapshot!(dump(
        "pub trait Encode = {\n  let encode: self => Json.t\n}\n\
         impl Encode for int = {\n  let encode = n => Json.int(n)\n}\n\
         pub derive Encode for record where 'field: Encode = {\n\
         \x20 let encode = value =>\n\
         \x20   Json.object(Fields.map(value, f => (f.name, Encode.encode(f.value))))\n\
         }\n\
         pub derive Encode for variant = {\n  let encode = _ => Json.null\n}\n\
         type secret = Secret(string)\n\
         @deriving(Encode)\ntype user = {id: int, s: secret, note?: string}\n\
         @deriving(Encode)\ntype page<'a> = {items: array<'a>}\n\
         @deriving(Encode)\ntype id = int\n\
         let ok = (u: user) => Encode.encode(u)\n"
    ));
}

#[test]
fn derive_attributes_are_checked_where_they_are_written() {
    // T409 (D329): an attribute of a derive written in Hex is checked as a
    // call where the type writes it, with `'field` the field's type: an
    // attribute in a place it does not go, an argument of the wrong type,
    // and a field whose type does not meet the attribute's `where`, each
    // pointing at the attribute; and the rules of the built-in derives
    // (D177, D178).
    insta::assert_snapshot!(dump(
        r#"pub trait Size = { let size: self => int }
impl Size for string = { let size = s => String.length(s) }
pub trait Check = { let check: self => array<string> }
pub derive Check for record = {
  @attribute(Field)
  let min: 'field => 'field = x => x
  @attribute(Field)
  let maxLength = (n: int): int where 'field: Size => n
  @attribute(OptionalField)
  let fallback: 'field => 'field = x => x
  @attribute(Type)
  let title: string => string = s => s
  let check = value => Fields.map(value, f => f.name)
}
pub trait Order = { let order: self => int }
pub derive Order for record = {
  @attribute(Field)
  let min: int => int = n => n
  let order = _ => 0
}
@deriving(Check)
@min(1)
type user = {
  @title("x") email: string,
  @Check.min("three") age: int,
  @maxLength(1) count: int,
  @maxLength(2) name: string,
  @fallback(1) level: int,
  @fallback(1) rank?: int,
  @Check.min(1) @Check.min(2) score: int,
  @Check.max(1) other: int,
}
@deriving(Check, Order)
type both = {@min(1) a: int, @Order.min(1) b: int}
"#
    ));
}

#[test]
fn validate_rules_are_checked_where_they_are_written() {
    // T416 (D154, D338): a rule of `@deriving(Validate)` is checked as a
    // call at its attribute: `@maxLength` needs `Validate.Length`, `@email`
    // `Validate.Text`, `@min` an argument of the field's type, `@nested`
    // a field whose type (or what its `array` holds) has `Validate.Rules`;
    // and the derive is for records only.
    insta::assert_snapshot!(dump(
        r#"type plain = {name: string}
@deriving(Validate)
type form = {
  @maxLength(1) count: int,
  @nested inner: plain,
  @min("x") n: int,
  @email age: int,
  @nested items: array<plain>,
}
@deriving(Validate)
type shape = Circle(int) | Square(int)
"#
    ));
}

#[test]
fn labeled_attribute_arguments_are_checked() {
    // T458 (D338 (a)): a labeled argument of an attribute is one of its
    // function's labels, given once, with a value of its type; a labeled
    // parameter that is not optional must be given; and the language's
    // decorators and the attributes of built-in derives take none. An
    // attribute for fields and optional fields reads the type inside the
    // `option` in `~optional=`, as where it is written.
    insta::assert_snapshot!(dump(
        r#"pub trait Check = { let check: self => array<string> }
pub derive Check for record = {
  @attribute(Field, OptionalField)
  let min = (n: 'field, ~message: string="small"): ('field => bool) where 'field: Ord => v => v >= n
  @attribute(Type)
  let title = (~name: string) => name
  let check = value => Fields.fold(value, [], (out, f) => out, ~optional=(out, f) =>
    switch (f.attrs.min, f.value) {
    | (Some(ok), Some(v)) => if ok(v) { out } else { Array.concat(out, [f.name]) }
    | _ => out
    })
}
@deriving(Check)
@title
type form = {
  @min(1, ~mesage="a") a: int,
  @min(1, ~message="a", ~message="b") b: int,
  @min(1, ~message=2) c: int,
  @min(1, ~message="ok") d?: int,
}
@deriving(Check)
@title(~name="t", ~size=2)
type other = {a: int}
@noShow(~x=1)
type secret = Secret(string)
@deriving(Http.Route)
type route = | @get("/", ~x=1) Home
"#
    ));
}

#[test]
fn derive_attributes_are_declared_and_read_by_name() {
    // T409 (D329): `@attribute(...)` names the places an attribute goes,
    // and no attribute is named like a decorator of the language (D178);
    // `f.attrs.x` reads one of its own block in its place, and
    // `f.attrs.Other.x` one of another derive written in Hex.
    insta::assert_snapshot!(dump(
        r#"pub trait Check = { let check: self => array<string> }
pub derive Check for record = {
  @attribute
  let bare = ()
  @attribute(Field, Somewhere)
  let odd = ()
  @attribute(Field)
  let noEq = ()
  @attribute(Field)
  let min: 'field => 'field = x => x
  @attribute(Type)
  let title: string => string = s => s
  let check = value => Fields.map(value, f => {
    let a = f.attrs.nope
    let b = f.attrs.title
    let c = self.attrs.Json.key
    let d = f.attrs.Other.x
    let e: option<int> = f.attrs.min
    f.name
  })
}
pub trait Other = { let other: self => int }
pub derive Other for variant = {
  @attribute(Constructor)
  let x = ()
  let other = _ => 0
}
"#
    ));
}

#[test]
fn constructors_are_found_from_the_expected_type() {
    // D331 (2), T430: two types of one module may each have a `Center`;
    // where the expected type is known, its constructor is taken: an
    // annotation, a parameter, a field, a function's result, the other
    // side of a comparison, an array, the payload of a generic constructor
    // and the patterns of a `switch` over each type. The constructors of
    // `Html.Css` need no `open` where a field's type is known. A
    // constructor passed as a function takes the result of the expected
    // function type.
    insta::assert_snapshot!(dump(
        r#"type align = Start | Center | End
type textAlign = Left | Center | Right
type box = {align: align, text: textAlign}
let a: align = Center
let t: textAlign = Center
let takes = (x: textAlign) => x
let passed = takes(Center)
let b: box = {align: Center, text: Center}
let gives = (): align => Center
let same = (x: textAlign) => x == Center
let flipped = (x: align) => Center == x
let both: array<textAlign> = [Left, Center]
let later = (x: textAlign) => [x, Center]
let some: option<align> = Some(Center)
let ok: result<textAlign, string> = Ok(Center)
let name = (x: align) =>
  switch x {
  | Start => "start"
  | Center => "center"
  | End => "end"
  }
let side = (x: textAlign) =>
  switch x {
  | Left => "left"
  | Center => "center"
  | Right => "right"
  }
let pair = (x: (align, textAlign)) =>
  switch x {
  | (Center, Center) => true
  | _ => false
  }
let style = Html.css({display: Flex, alignItems: Center, padding: Px(8)})
type length = Px(int) | Auto
type gap = Px(int) | Wide
let toLength: int => length = Px
let gaps: array<gap> = [Wide, Px(2)]
"#
    ));
}

#[test]
fn the_expected_type_reaches_pipes_generic_arguments_and_tuples() {
    // D367, R from the T450 sweep: a bare constructor or `{}` also takes
    // the type of the first parameter when piped, the type a generic
    // parameter has from the arguments before it, and the type of its
    // place in a tuple (also inside an array, and as a function's result).
    insta::assert_snapshot!(dump(
        r#"type align = Start | Center | End
type textAlign = Left | Center | Right
type opts = {a?: int, b?: string}
let rank = (x: align) => x == Start
let piped = Center->rank
let fromOpts = (o: opts) => o.a
let emptyPiped = {}->fromOpts
let push = (xs: array<align>) => {
  let mut ys = xs
  ys->Array.push(Center)
  ys
}
let pushEmpty = (xs: array<opts>) => {
  let mut ys = xs
  ys->Array.push({})
  ys
}
let set = (m: Map.t<string, textAlign>) => {
  let mut n = m
  n->Map.set("k", Center)
  n
}
let has = (xs: array<align>) => xs->Array.includes(Center)
let orElse = (o: option<textAlign>) => o->Option.getOr(Center)
let pick = (a: 'a, b: 'a): 'a => b
let picked = (x: align) => pick(x, Center)
let pair: (align, textAlign) = (Center, Center)
let rows: array<(int, align)> = [(1, Center), (2, End)]
let gives = (): (textAlign, int) => (Center, 1)
let nested: array<array<align>> = [[Center]]
"#
    ));
}

#[test]
fn a_recursive_function_knows_its_annotations_in_its_body() {
    // As any other annotated function: a record, a constructor and `{}`
    // given to it take the types it says, and so does a field of what it
    // gives; also of the others of an `and`, and of a local function.
    insta::assert_snapshot!(dump(
        r#"type step = {x: int, y: int}
type cell = {x: int, y: int}
type align = Start | Center | End
type textAlign = Left | Center | Right
type opts = {a?: int, b?: string}
let rec walk = (n: int, at: step): step => {
  if n <= 0 { return at }
  walk(n - 1, {x: at.x + 1, y: at.y})
}
let rec turn = (n: int, a: align): align => if n == 0 { a } else { turn(n - 1, Center) }
let rec far = (n: int): cell => if n == 0 { {x: 0, y: 1} } else { {x: far(n - 1).x + 1, y: 2} }
let rec size = (n: int, o: opts): int => if n == 0 { o.a ?? 7 } else { size(n - 1, {}) }
let rec ping = (n: int, at: cell): cell => pong(n - 1, ~from={x: at.y, y: at.x}, {x: 1, y: 2})
and pong = (n: int, ~from: option<cell>=?, at: cell): cell => if n == 0 { from ?? at } else { ping(n, at) }
let rec given = (n: int, ~at: step={x: 1, y: 2}): int => if n == 0 { at.x } else { given(n - 1, ~at={x: n, y: 2}) }
let outer = (n: int): step => {
  let rec inner = (n: int, at: step): step => if n == 0 { at } else { inner(n - 1, {x: at.x * 2, y: 0}) }
  inner(n, {x: 1, y: 1})
}
let rec some = (n: int, f): int => if n == 0 { f(0) } else { some(n - 1, k => f(k) + 1) }
let rec repeat = (x: 'a, n: int): array<'a> => if n == 0 { [] } else { [x]->Array.concat(repeat(x, n - 1)) }
let twice = (repeat("a", 2), repeat(1, 2))
"#
    ));
    // A type variable stays the one type its caller chose, and an error in
    // an annotation is reported once.
    insta::assert_snapshot!(dump(
        r#"let rec poly = (x: 'a, n: int): int => if n == 0 { 0 } else { poly("s", n - 1) }
let rec deeper = (x: 'a, n: int): int => if n == 0 { 0 } else { deeper([x], n - 1) }
let rec one = (x: 'a): int => other(x)
and other = (y: 'b): int => one("s")
let outer = (n: int): int => {
  let rec inner = (x: 'c, n: int): int => if n == 0 { 0 } else { inner("s", n - 1) }
  inner(1, n)
}
let rec equal = (x: 'a, y: 'a): bool => x == y || equal(y, x)
let rec text = (n: int): string => text("a")
let rec wrong = (n: array<int, int>, ~o: int=?): int => wrong([1], ~o=1)
"#
    ));
}

#[test]
fn a_record_takes_the_type_expected_in_a_constructor_an_array_and_a_tuple() {
    // D447: two types have these fields, and the place says which it is, as
    // for a constructor of two types (D331, D367).
    insta::assert_snapshot!(dump(
        r#"type step = {x: int, y: int}
type cell = {x: int, y: int}
type opts = {a?: int, b?: string}
let ok = (n: int): result<cell, string> => {
  if n == 0 { return Error("none") }
  Ok({x: n, y: 1})
}
let some: option<cell> = Some({x: 1, y: 1})
let many: array<cell> = [{x: 1, y: 1}, {x: 1, y: 2}]
let pair: (cell, step) = ({x: 1, y: 1}, {x: 1, y: 1})
let deep: option<array<(int, cell)>> = Some([(1, {x: 1, y: 1})])
let first = (c: cell): int => c.x
let read = {x: 1, y: 1}->first
let same = (c: cell): bool => c == {x: 1, y: 1}
let after = (c: cell) => [c, {x: 1, y: 1}]
let wrapped: option<opts> = Some({a: 1})
"#
    ), @r#"
ok: int => result<cell, string>
some: option<cell>
many: array<cell>
pair: (cell, step)
deep: option<array<(int, cell)>>
first: cell => int
read: int
same: cell => bool
after: cell => array<cell>
wrapped: option<opts>
"#);
    // With no type expected, the fields decide as before; and a record that
    // is not of the expected type is an error at the record.
    insta::assert_snapshot!(dump(
        r#"type step = {x: int, y: int}
type cell = {x: int, y: int}
type point = {x: int, z: int}
let open_ = Some({x: 1, y: 1})
let nearest = [{x: 1, z: 1}]
let wrong: option<cell> = Some({x: 1, z: 1})
let text: option<string> = Some({x: 1, z: 1})
"#
    ), @r#"
open_: option<'a>
nearest: array<point>
wrong: option<cell>
text: option<string>

error: cannot tell which record type this is
 --> test.hex:4:18
  |
4 | let open_ = Some({x: 1, y: 1})
  |                  ^^^^^^^^^^^^ this could be `step` or `cell`
  |
  = help: annotate it, as in `let x: step = {...}`

error: `cell` has no field `z`
 --> test.hex:6:39
  |
6 | let wrong: option<cell> = Some({x: 1, z: 1})
  |                                       ^ unknown field
  |
  = help: did you mean `x`?

error: missing field `y` in `cell`
 --> test.hex:6:32
  |
6 | let wrong: option<cell> = Some({x: 1, z: 1})
  |                                ^^^^^^^^^^^^ `y` not given
  |
  = help: add `y` with a value, as in `y: ...`

error: mismatched types
 --> test.hex:7:28
  |
7 | let text: option<string> = Some({x: 1, z: 1})
  |           -------------- expected because of this annotation
  |                            ^^^^^^^^^^^^^^^^^^ expected `option<string>`, found `option<point>`
"#);
}

#[test]
fn a_shared_constructor_without_an_expected_type_names_its_types() {
    // D331 (2) rule 3: with no expected type, a name that two visible
    // types have is an error that names them and suggests an annotation;
    // `let x = Center` and a parameter without one that is matched at once
    // give no type. One type's name alone is still chosen (rule 2).
    insta::assert_snapshot!(dump(
        r#"type align = Start | Center | End
type textAlign = Left | Center | Right
let x = Center
let f = v =>
  switch v {
  | Center => 1
  | _ => 0
  }
let g = Center == Center
let fine = Start
"#
    ));
}

#[test]
fn a_missing_shared_constructor_names_its_type() {
    // D331 (2): a `switch` that misses a case names the type beside a
    // constructor whose name another visible type has too, and only then.
    insta::assert_snapshot!(dump(
        r#"type align = Start | Center | End
type textAlign = Left | Center | Right
let name = (x: align) =>
  switch x {
  | Start => "start"
  }
let side = (x: textAlign) =>
  switch x {
  | Left => "left"
  | Right => "right"
  }
"#
    ));
}

#[test]
fn files_read_when_building() {
    // D326, D346, T447: `Fs.embedText` and `Fs.embedBytes` take a path
    // written in the call, as a string or a template with no `${ }`, also
    // through `->`. A path held in a value, an absolute one, one whose `..`
    // leaves the package's folder, one with no file name, and the function
    // named as a value are errors at the call.
    insta::assert_snapshot!(dump(
        r#"let text: string = Fs.embedText("samples/hello.hex")
let logo: bytes = Fs.embedBytes(`assets/./logo.png`)
let piped = "notes/../readme.md"->Fs.embedText
let name = "a.txt"
let fromValue = Fs.embedText(name)
let fromTemplate = Fs.embedText(`${name}`)
let absolute = Fs.embedBytes("/etc/hosts")
let above = Fs.embedText("assets/../../secret.txt")
let folder = Fs.embedText("assets/..")
let asValue = Fs.embedText
let partly = Fs.embedBytes(...)
"#
    ));
}

#[test]
fn errors_around_open_name_both() {
    // T449 (D322 item 7, WEB12): `open Html` brings `content`, and the
    // file's own `content`, further down as in `site/web`'s pages, is not
    // visible yet; the first error at the use names both. A `let` that
    // calls its own name without `rec` gets the `open`'s too.
    insta::assert_snapshot!(dump(
        r#"open Html

let page = (blocks: array<string>): array<Html.t> => content(~shift=0, blocks)

let content = (~shift: int=-1, blocks: array<string>): array<Html.t> =>
  blocks->Array.map(b => text(`${shift} ${b}`))

let title = (t: string): string => title(t)
"#
    ));
}

#[test]
fn errors_around_open_name_the_constructor_it_brings() {
    // T449 (WEB7, D331 (2) (ii)): Aurelle's button opens
    // `Html.Css.Selector` and has its own `Small`, which wins where no type
    // is expected. Piped into `rule`, the selector's is expected and taken
    // (D367); a value made from the file's own `Small` is then a plain
    // mismatch at the value. (Before D367 the pipe expected nothing, and
    // the mismatch at `Small` named the `open` and `Html.Css.Selector.Small`.)
    insta::assert_snapshot!(dump(
        r#"open Html.Css.Selector
open Html.Css

type size = Small | Regular | Roomy

let sized = (s: size): string =>
  switch s {
  | Small => "au-btn--s"
  | Regular => ""
  | Roomy => "au-btn--l"
  }

let smallRule = (): rule => Small->rule({fontSize: Px(14)})
let small = Small
let ownRule = (): rule => small->rule({fontSize: Px(14)})
"#
    ));
}

#[test]
fn contracts_give_their_handlers_types() {
    // D330, T425: `@deriving(Http.Contract)` writes `handlers<'e>` beside
    // a contract `t` (`apiHandlers` beside `api`): per route, the request,
    // the route's record when it carries one and the body when it takes
    // one, to `result<answer, 'e>`. `Http.contract` and
    // `Http.Contract.handle` take the error and the routes of the handlers.
    insta::assert_snapshot!(dump(
        r#"@deriving(Json, Http.Schema)
type user = {id: int, name: string}
@deriving(Json, Http.Schema)
type todo = {title: string}
@deriving(Json, Http.Schema)
type rejected = TitleEmpty

@deriving(Http.Route)
type route =
  | @Http.Route.get("/users/:id") User({id: int})
  | @Http.Route.post("/todos") AddTodo
  | @Http.Route.get("/") Home

@deriving(Http.Contract)
@routes(route)
type api = {
  user: user,
  addTodo: todo => result<todo, rejected>,
}

let handlers: apiHandlers<string> = {
  user: (_req, {id}) => Ok({id, name: "Ana"}),
  addTodo: (_req, t) => Ok(Ok(t)),
}
let userOf = handlers.user
let app = Http.router()->Http.contract(handlers)
let pages = (req: Http.request, r: route) =>
  switch r {
  | Home => Ok(Http.text("home"))
  | User(_) | AddTodo => Http.Contract.handle(handlers, req, r)
  }
"#
    ));
}

#[test]
fn clients_call_the_routes_of_their_contract() {
    // D330, T426: `@deriving(Http.Contract)` writes `client` beside a
    // contract (`apiClient` beside `api`): per route, its record when it
    // carries one and its body when it takes one, to `result<answer,
    // Http.callError>`. `Http.client` gives one when its type is known to be
    // one; a body of another type is a type error at the call.
    insta::assert_snapshot!(dump(
        r#"@deriving(Json, Http.Schema)
type user = {id: int, name: string}
@deriving(Json, Http.Schema)
type todo = {title: string}
@deriving(Json, Http.Schema)
type rejected = TitleEmpty

@deriving(Http.Route)
type route =
  | @Http.Route.get("/users/:id") User({id: int})
  | @Http.Route.post("/todos") AddTodo
  | @Http.Route.put("/todos/:id") Rename({id: int})
  | @Http.Route.get("/") Home

@deriving(Http.Contract)
@routes(route)
type api = {
  user: user,
  addTodo: todo => result<todo, rejected>,
  rename: todo => todo,
}

let api: apiClient = Http.client("http://localhost:8080")
let userCall = api.user
let addCall = api.addTodo
let renameCall = api.rename
let added = api.addTodo({title: "Milk"})
let wrongBody = api.addTodo(5)
let wrongParams = api.user({id: "7"})
let noParams = api.user()
let unknown = Http.client("http://localhost:8080")
let notOne: int = Http.client("http://localhost:8080")
"#
    ));
}

#[test]
fn contracts_check_their_routes_and_handlers() {
    // T425: a field with no route of its name, a body on a `GET`, a type
    // with no `Json.Codec`, one with no `Http.Schema` (T427), routes that
    // are not a type with
    // `@deriving(Http.Route)`, no `@routes` at all; then a handler left
    // out, one answering another type, and handlers of another type given
    // to `Http.contract` or for a route of another type to `handle`.
    insta::assert_snapshot!(dump(
        r#"@deriving(Json, Http.Schema)
type user = {id: int, name: string}
type secret = {key: string}
type kind = Red | Blue

@deriving(Http.Route)
type route =
  | @Http.Route.get("/users/:id") User({id: int})
  | @Http.Route.post("/todos") AddTodo
  | @Http.Route.get("/") Home
  | @Http.Route.get("/kind/:kind") Kind({kind: kind, color?: kind, page?: int})

@deriving(Http.Route)
type other = | @Http.Route.get("/x") X

@deriving(Http.Contract)
@routes(route)
type api = {
  usr: user,
  home: user => user,
  addTodo: secret,
}

type plain = {name: string}

@deriving(Http.Contract)
@routes(plain)
type notRoutes = {name: string}

@deriving(Http.Contract)
type bare = {home: string}

@deriving(Json)
type unschemed = {id: int}

@deriving(Http.Contract)
@routes(route)
type noSchema = {user: unschemed, kind: string}

@deriving(Http.Contract)
@routes(route)
type good = {user: user, addTodo: user => user}

let missing: goodHandlers<string> = {
  user: (_req, {id}) => Ok({id, name: "x"}),
}
let wrongAnswer: goodHandlers<string> = {
  user: (_req, {id}) => Ok("no"),
  addTodo: (_req, u) => Ok(u),
}
let given: plain = {name: "x"}
let notHandlers = Http.router()->Http.contract(given)
let handlers: goodHandlers<string> = {
  user: (_req, {id}) => Ok({id, name: "x"}),
  addTodo: (_req, u) => Ok(u),
}
let otherError: Http.router<int> = Http.router()->Http.contract(handlers)
let otherRoute = (req: Http.request) => Http.Contract.handle(handlers, req, X)
"#
    ));
}

#[test]
fn a_function_filled_in_later_keeps_the_closure_it_is() {
    // `f(1, ...)`, `f(_)` and `1->f(...)` give a function that calls `f`
    // later, so a parameter used so is kept, and a closure that changes a
    // `let mut` variable cannot be given for it. Taking it for a call let
    // two tasks change the variable at once.
    insta::assert_snapshot!(dump(
        r#"let rest = (f: (int, int) => int) => f(1, ...)
let hole = (f: int => int) => f(_)
let piped = (f: (int, int) => int) => 1->f(...)
let now = (f: (int, int) => int) => f(1, 2)

let a = () => {
  let mut n = 0
  rest((_, k) => { n = n + k
    n })
}
let b = () => {
  let mut n = 0
  hole(k => { n = n + k
    n })
}
let c = () => {
  let mut n = 0
  piped((_, k) => { n = n + k
    n })
}
let fine = () => {
  let mut n = 0
  now((_, k) => { n = n + k
    n })
}
"#
    ));
}

#[test]
fn closures_the_stdlib_keeps_without_a_mark() {
    // What a function of the stdlib does with a closure is read from its
    // body when no mark tells it: the key of `rateLimit` runs on the task of
    // each request. `Sql.transaction` runs its function on the spot.
    insta::assert_snapshot!(dump(
        r#"let limited = () => {
  let mut n = 0
  Http.Middleware.rateLimit(~limit=1, ~window=Duration.seconds(1), ~key=_ => {
    n = n + 1
    "k"
  })
}
let fine = (db: Sql.t<Sqlite.dialect>) => {
  let mut n = 0
  let done = Sql.transaction(db, _ => {
    n = n + 1
    Ok(n)
  })
  (done, n)
}
"#
    ));
}

#[test]
fn a_parameter_with_two_names_keeps_a_closure_by_either() {
    // `h` is the closure too, so `later` gives it to another task: eight
    // tasks changed one array, and crashed.
    insta::assert_snapshot!(dump(
        r#"let later = (s: Task.scope, (g as h): () => unit) => {
  let _ = s->Task.spawn(() => h())
}
let keep = ((g as h)) => g
let either = ((g | g)) => g
let here = ((g as h)) => {
  g()
  h()
}
let run = () => {
  let mut xs = []
  Task.scope(s => later(s, () => xs->Array.push(1)))
  let f = keep(() => xs->Array.push(2))
  let g = either(() => xs->Array.push(3))
  here(() => xs->Array.push(4))
  (f, g, xs)
}
"#
    ));
}

#[test]
fn closures_in_a_derive_change_no_let_mut_later() {
    // The body of a derive follows the rules of any function: `Fields.map`
    // runs its closure on the spot, `Task.both` does not.
    insta::assert_snapshot!(dump(
        r#"trait Enc = { let enc: self => int }
derive Enc for record = {
  let enc = value => {
    let mut n = 0
    let _ = Fields.map(value, _ => { n = n + 1 })
    let _ = Task.both(() => { n = n + 1 }, () => { n = n + 1 })
    n
  }
}
"#
    ));
}

#[test]
fn an_attribute_is_read_at_the_type_it_was_written_at() {
    // Each use of an attribute chooses its type variables, so the derive
    // cannot read a value of one: `'field` is known on a field, and on the
    // type it is the type itself. The derive read `@min(3)` as a string.
    insta::assert_snapshot!(dump(
        r#"trait Chk = { let chk: self => string }
derive Chk for record = {
  @attribute(Field)
  let min = (n: 'b): 'b => n
  let chk = value => {
    let xs = Fields.map(value, f => switch f.attrs.min {
      | Some(m) => {
        let s: string = m
        s
      }
      | None => ""
    })
    xs->Array.join(",")
  }
}

trait Low = { let low: self => string }
derive Low for record = {
  @attribute(Type)
  let least = (n: 'field): 'field => n
  let low = _ => switch self.attrs.least {
    | Some(m) => {
      let s: string = m
      s
    }
    | None => ""
  }
}

trait Test = { let test: self => bool }
derive Test for record = {
  @attribute(Type)
  let rule = (f: 'field => bool): ('field => bool) => f
  let test = value => switch self.attrs.rule {
    | Some(f) => f(value)
    | None => true
  }
}
@deriving(Test)
@rule(v => v.a > 1)
type fine = {a: int}
@deriving(Test)
@rule((v: string) => v == "x")
type wrong = {a: int}
"#
    ));
}

#[test]
fn an_attribute_that_a_spread_copies_names_one_constructor() {
    // `A` is found by the type the attribute takes, and a derive has one of
    // its own for records and for variants: the code, written once, cannot
    // be both.
    insta::assert_snapshot!(dump(
        r#"type left = | Center(int) | A
type right = | B | A
trait Pos = { let pos: self => string }
derive Pos for record = {
  @attribute(Field)
  let at = (p: left): left => p
  let pos = _ => "record"
}
derive Pos for variant = {
  @attribute(Field)
  let at = (p: right): right => p
  let pos = _ => "variant"
}
@deriving(Pos)
type base = {@at(A) item: int}
@deriving(Pos)
type fine = {...base}
@deriving(Pos)
type wrong = | V({...base})
"#
    ));
}

#[test]
fn a_document_is_of_a_contract() {
    // Any type was accepted here, and `Type.make()` alone became `unit`: the
    // code generator then said it "cannot be compiled yet".
    insta::assert_snapshot!(dump(
        r#"@deriving(Json, Http.Schema)
type user = {id: int}
@deriving(Http.Route)
type route = | @Http.Route.get("/users/:id") User({id: int})
@deriving(Http.Contract)
@routes(route)
type api = {user: user}
type same = api

let fine: Type.t<same> = Type.make()
let document = Http.Contract.openapi(fine, ~title="t", ~version="1")
let write = Http.Contract.openapi(_, ~title="t", ~version="1")
let written = write(fine)
let which = Http.Contract.openapi(Type.make(), ~title="t", ~version="1")
let other: Type.t<user> = Type.make()
let wrong = other->Http.Contract.openapi(~title="t", ~version="1")
let any = (c: Type.t<'c>) => Http.Contract.openapi(c, ~title="t", ~version="1")
"#
    ), @r#"
fine: Type.t<api>
document: string
write: Type.t<api> => string
written: string
which: string
other: Type.t<user>
wrong: string
any: Type.t<'c> => string

error: the contract of `Http.Contract.openapi(...)` is not known
  --> test.hex:14:13
   |
14 | let which = Http.Contract.openapi(Type.make(), ~title="t", ~version="1")
   |             ^^^^^^^^^^^^^^^^^^^^^ the document of which contract?
   |
   = help: give it the type `@deriving(Http.Contract)` is written on: `let api: Type.t<Api.t> = Type.make()`

error: `Http.Contract.openapi` writes the document of a contract
  --> test.hex:16:20
   |
16 | let wrong = other->Http.Contract.openapi(~title="t", ~version="1")
   |                    ^^^^^^^^^^^^^^^^^^^^^ `user` is not one
   |
   = help: give it the type `@deriving(Http.Contract)` is written on: `let api: Type.t<Api.t> = Type.make()`

error: the contract of `Http.Contract.openapi(...)` is not known
  --> test.hex:17:30
   |
17 | let any = (c: Type.t<'c>) => Http.Contract.openapi(c, ~title="t", ~version="1")
   |                              ^^^^^^^^^^^^^^^^^^^^^ the document of which contract?
   |
   = help: give it the type `@deriving(Http.Contract)` is written on: `let api: Type.t<Api.t> = Type.make()`
"#);
}

#[test]
fn a_contract_is_served_by_a_call() {
    // The error of the handlers is the router's, which only a call says:
    // through `mount`, the router read an `int` as a `string`, and crashed.
    insta::assert_snapshot!(dump(
        r#"@deriving(Json, Http.Schema)
type user = {id: int}
@deriving(Http.Route)
type route = | @Http.Route.get("/users/:id") User({id: int})
@deriving(Http.Contract)
@routes(route)
type api = {user: user}
let handlers: apiHandlers<int> = {user: (_req, _) => Error(4096)}

let fine = Http.router()->Http.contract(handlers)
let mount = Http.contract(_, handlers)
let app: Http.router<string> = mount(Http.router())
let serve = Http.contract
let answer = (req: Http.request) => Http.Contract.handle(handlers, req, ...)
"#
    ));
}

#[test]
fn a_function_that_changes_its_argument_is_called() {
    insta::assert_snapshot!(dump(
        r#"let f = () => {
  let mut xs = [1]
  xs->Array.push(2)
  Array.push(xs, 3)
  let push = Array.push
  let nine = Array.push(_, 9)
  let more = Array.push(xs, ...)
  let read = Array.length
  [[1]]->Array.forEach(Array.reverse)
  read(xs)
}
"#
    ));
}

#[test]
fn let_rec_defines_functions() {
    insta::assert_snapshot!(dump(
        r#"let rec xs = Some(f)
and f = (n: int) => n
let g = () => {
  let rec k = 5
  k
}
"#
    ));
}

#[test]
fn what_is_generic_in_a_let_that_takes_a_tuple_apart() {
    // A value that reads a `let mut` or runs code in a `${ }` is made once,
    // at one type; a generic one is made again at each use.
    insta::assert_snapshot!(dump(
        r#"let text = (n: int) => `${n}`
let f = () => {
  let (none, same, n) = (None, x => x, 1)
  let once = (None, `${text(1)}`)
  let mut m = 1
  let pair = x => (x, m)
  let read = (None, m)
  m = 2
  let Some(few) = Some([]) else { return m }
  let _ = few
  let _ = (a, b) => a + b
  let strings = (none->Option.getOr("s"), same("s"))
  let ints = (none->Option.getOr(n), same(n))
  pair("a")
  m
}
let two = () => {
  let mut m = 1
  let pair = x => (x, m)
  m = 2
  pair(1)
  pair("a")
}
"#
    ));
}

#[test]
fn what_a_derive_cannot_be() {
    // A trait with a type parameter gave "expected `'t`, found `'t`" or an
    // internal error, and `self` in an attribute blamed the type that used it.
    insta::assert_snapshot!(dump(
        r#"trait Conv<'t> = {let conv: self => 't}
derive Conv for record where 'field: Conv = {
  let conv = v => Fields.fold(v, None, (_, f) => Some(Conv.conv(f.value)))
}
trait Chk = {let chk: self => bool}
derive Chk for record = {
  @attribute(Type)
  let rule = (f: self => bool) => f
  let chk = v => switch self.attrs.rule {
  | Some(r) => r(v)
  | None => true
  }
}
"#
    ));
}

#[test]
fn an_attribute_does_not_ask_for_the_type_that_writes_it() {
    // It is made once for all of them. `Fields.list` gave `()` for an array,
    // `Fields.build` a record that is none, and the names were "".
    insta::assert_snapshot!(dump(
        r#"trait Zero = {let zero: () => self}
trait Swap = {let swap: self => array<string>}
derive Swap for record where 'field: Zero, 'field: Show = {
  @attribute(Type)
  let top = (word: string): string => word
  @attribute(Field)
  let list = () => Fields.list(f => f.name)
  @attribute(Field)
  let build = (word: string): string => {
    let made = Fields.build(f => Zero.zero())
    `${word} ${Fields.map(made, f => `${f.value}`)->Array.join("+")}`
  }
  @attribute(Field)
  let inside = (word: string): (() => string) => () => `${word} ${self.name} ${self.arguments}`
  @attribute(Field)
  let other = (word: string): string => self.attrs.top ?? word
  @attribute(Field)
  let named = (word: string): string => {
    let keep = (x: self) => word
    word
  }
  let swap = value => Fields.map(value, f => f.attrs.build ?? "none")
}
derive Swap for variant where 'field: Zero = {
  @attribute(Constructor)
  let all = Constructors.list(c => c.name)
  let swap = value => Constructors.match(value, c => c.attrs.all ?? [])
}
"#
    ));
}

#[test]
fn an_attribute_asks_no_trait_of_what_the_type_is_used_with() {
    // Nobody was asked whether `'a` has it: `Swap.swap({n: secret})` compared
    // what `@noEq` says is not compared, and functions.
    let program = |attribute: &str| {
        format!(
            r#"trait Swap = {{let swap: self => array<string>}}
derive Swap for record = {{
  @attribute(Field)
  let hook = (f: 'field => string): ('field => string) => f
  let swap = value => Fields.map(value, f => switch f.attrs.hook {{
  | Some(h) => h(f.value)
  | None => "none"
  }})
}}
@deriving(Swap)
type t<'a> = {{{attribute} n: 'a}}
"#
        )
    };
    insta::assert_snapshot!(dump(&program("@hook((x: 'a) where 'a: Eq => `${x == x}`)")));
    insta::assert_snapshot!(dump(&program("@hook((x: 'a) => `${x == x}`)")));
    let fine = dump(&program("@hook((x: 'a) => \"a\")"));
    assert!(!fine.contains("error"), "{fine}");
}

#[test]
fn a_computed_attribute_has_one_type() {
    // The `Shared` was made again at each read, so what a field put in it
    // was lost.
    let program = |attribute: &str| {
        format!(
            r#"trait Swap = {{let swap: self => array<string>}}
derive Swap for record where 'field: Show = {{
  @attribute(Field)
  {attribute}
  let swap = value => Fields.map(value, f => if Option.isSome(f.attrs.seen) {{ "yes" }} else {{ "no" }})
}}
@deriving(Swap)
type t = {{@seen n: int, m: string}}
"#
        )
    };
    insta::assert_snapshot!(dump(&program(
        "let seen = {\n    let all: Shared.t<array<'field>> = Shared.make([])\n    all\n  }"
    )));
    for fine in [
        "let seen: array<'field> = []",
        "let seen = Shared.make([1])",
        "let seen = (): Shared.t<array<'field>> => Shared.make([])",
    ] {
        let said = dump(&program(fine));
        assert!(!said.contains("error"), "{fine}: {said}");
    }
}

#[test]
fn the_field_of_an_attribute_on_a_constructor_is_shown() {
    let program = |places: &str, attribute: &str| {
        format!(
            r#"trait Swap = {{let swap: self => array<string>}}
derive Swap for variant where 'field: Show = {{
  @attribute({places})
  {attribute}
  let swap = value => Constructors.match(value, c => [if Option.isSome(c.attrs.hook) {{ "yes" }} else {{ "no" }}])
}}
@deriving(Swap)
type t = @hook("a") Aa(int) | Bb
"#
        )
    };
    let inside =
        "let hook = (w: string): string => {\n    let z = (x: 'field): string => \"a\"\n    w\n  }";
    insta::assert_snapshot!(dump(&program("Constructor", inside)));
    for (places, fine) in [
        ("Constructor", "let hook = (x: 'field): string => \"a\""),
        ("Constructor", &*inside.replace("'field", "'a")),
        ("Constructor, Type", "let hook = (x: string): string => x"),
    ] {
        let said = dump(&program(places, fine));
        assert!(!said.contains("error"), "{fine}: {said}");
    }
}

#[test]
fn an_attribute_goes_where_the_block_of_its_shape_has_it() {
    // It was dropped without a word when only the other block had the place,
    // and so was the second of one name in a block.
    insta::assert_snapshot!(dump(
        r#"trait Redact = {let redact: self => array<string>}
derive Redact for record where 'field: Show = {
  @attribute(Field)
  let hide = ()
  let redact = value => Fields.map(value, f => if Option.isSome(f.attrs.hide) { "***" } else { `${f.value}` })
}
derive Redact for variant where 'field: Show = {
  @attribute(Constructor)
  let hide = ()
  let redact = value => Constructors.match(value, c => if Option.isSome(c.attrs.hide) { ["***"] } else { Fields.map(c, f => `${f.value}`) })
}
@deriving(Redact)
type login = {user: string, @hide password: string}
@deriving(Redact)
type event = @hide Reset(string) | Login({user: string, @hide password: string})
@deriving(Redact)
type copy = Login({...login})
trait Twice = {let twice: self => int}
derive Twice for record = {
  @attribute(Field)
  let mark = ()
  @attribute(Type)
  let mark = ()
  let twice = _ => 1
}
"#
    ));
}

#[test]
fn a_public_trait_names_no_private_type() {
    insta::assert_snapshot!(dump(
        r#"type hidden = {a: int}
pub trait Tr = {
  let op: self => hidden
  let fine: self => int
}
trait Own = { let op: self => hidden }
pub(package) trait Mid = { let other: hidden => self }
"#
    ));
}

#[test]
fn a_schema_is_no_value_of_a_function() {
    // `hex db` reads the tables where the call is written, and saw none.
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table)
@name("users")
type user = {@primary id: int}
let make = Sqlite.schema
let twice = [Postgres.schema]
pub let schema = Sqlite.schema("main", [users])
"#
    ));
}

#[test]
fn a_type_that_holds_one_with_an_impl_for_some_needs_what_that_needs() {
    // Each was accepted, and crashed: `==`, `Map`, `${}` and a derive ran
    // the `impl` of `box` on a string, as if it were a number.
    let types = r#"type box<'a> = {v: 'a}
impl Eq for box<'a> where 'a: Num, 'a: Eq = { let equal = (a, b) => a.v + a.v == b.v + b.v }
impl Show for box<'a> where 'a: Num, 'a: Show = { let show = a => `${a.v + a.v}` }
type holder<'a> = {b: box<'a>}
type names = {only: box<string>}
type rec tree<'a> = Leaf | Node({at: array<tree<'a>>, b: option<box<'a>>})
"#;
    insta::assert_snapshot!(dump(&format!(
        r#"{types}let eq = {{b: {{v: "x"}}}} == {{b: {{v: "y"}}}}
let inside = {{only: {{v: "x"}}}} == {{only: {{v: "y"}}}}
let shown = `${{{{b: {{v: "x"}}}}}}`
let deep = (a: tree<string>, b: tree<string>) => a == b
let generic = (a: holder<'a>, b: holder<'a>): bool where 'a: Eq => a == b
"#
    )));
    let right = dump(&format!(
        r#"{types}let eq = {{b: {{v: 1}}}} == {{b: {{v: 2}}}}
let shown = `${{{{b: {{v: 1.5}}}}}}`
let deep = (a: tree<int>, b: tree<int>) => a == b
let generic = (a: holder<'a>, b: holder<'a>): bool where 'a: Eq, 'a: Num => a == b
let open_ = (a, b) => {{b: {{v: a}}}} == {{b: {{v: b}}}}
"#
    ));
    assert!(!right.contains("error"), "{right}");
}

#[test]
fn a_trait_is_looked_for_as_deep_as_types_go() {
    // The look stopped after 1000 types and took the rest for right, so
    // `==` ran the `impl` of `box` on a string, and crashed.
    let program = |held: &str| {
        let mut text = format!(
            "type box<'a> = {{v: 'a}}\n\
             impl Eq for box<'a> where 'a: Num, 'a: Eq = {{\n  \
             let equal = (a, b) => a.v + a.v == b.v + b.v\n}}\n\
             type t0 = {{f0: box<{held}>}}\n"
        );
        for i in 1..1100 {
            text += &format!("type t{i} = {{f{i}: t{}}}\n", i - 1);
        }
        text + "let same = (a: t1099, b: t1099) => a == b\n"
    };
    // The second look at the types goes as deep on the stack.
    let checks = move || {
        let wrong = dump(&program("string"));
        let said = "error: cannot use `==` on `t1099`";
        assert!(wrong.contains(said), "{wrong}");
        let right = dump(&program("int"));
        assert!(!right.contains("error"), "{right}");
    };
    let thread = std::thread::Builder::new().stack_size(64 << 20);
    thread.spawn(checks).unwrap().join().unwrap();
}

#[test]
fn an_impl_for_one_type_says_nothing_of_the_others() {
    // `holder<string>` compared the functions: code no backend takes.
    insta::assert_snapshot!(dump(
        r#"type box<'a> = {v: 'a, f: () => int}
impl Eq for box<int> = { let equal = (a, b) => a.v == b.v }
type holder<'a> = {b: box<'a>}
let numbers = {b: {v: 1, f: () => 1}} == {b: {v: 1, f: () => 2}}
let names = {b: {v: "x", f: () => 1}} == {b: {v: "x", f: () => 2}}
"#
    ));
}

#[test]
fn a_derive_needs_what_the_impl_of_a_field_needs() {
    // Both were accepted, and crashed.
    insta::assert_snapshot!(dump(
        r#"type box<'a> = {v: 'a}
trait Look = { let look: self => string }
impl Look for box<'a> where 'a: Num, 'a: Show = { let look = a => `${a.v + a.v}` }
derive Look for record where 'field: Look = {
  let look = value => Fields.map(value, f => Look.look(f.value))->Array.join(",")
}
@deriving(Look)
type holder<'a> = {b: box<'a>}
@deriving(Look)
type names = {b: box<string>}
@deriving(Look)
type numbers = {b: box<int>}
"#
    ));
}

#[test]
fn what_a_value_turns_out_to_be_has_the_traits_asked_before() {
    // The error was dropped, and its type left unknown.
    insta::assert_snapshot!(dump(
        r#"type held = {v: int, f: () => int}
let field = x => {
  let _ = x + x
  x.v
}
let pattern = x => {
  let _ = x == x
  let {f} = x
  f()
}
let loop = x => {
  let _ = x + x
  for y in x { Console.log(y) }
}
"#
    ));
}

#[test]
fn an_opaque_alias_has_what_its_impls_say_in_its_own_file() {
    // The traits of what it stands for were enough there, and the `impl`
    // ran on a string: it crashed. They are needed too: an operator there is
    // that of what it stands for, so `+` on an array is still refused. With
    // its own `Eq` it is ordered only by its own `Ord`, as elsewhere.
    let types = r#"opaque type t<'a> = array<'a>
let list = (a: t<'a>): array<'a> => a
let make = (v: 'a): t<'a> => [v]
impl Eq for t<'a> where 'a: Num, 'a: Eq = {
  let equal = (a, b) => list(a)->Array.map(x => x + x) == list(b)->Array.map(x => x + x)
}
impl Show for t<'a> where 'a: Num, 'a: Show = {
  let show = a => `${list(a)->Array.map(x => x + x)}`
}
impl Num for t<'a> where 'a: Num = {
  let add = (a, _) => a
  let subtract = (a, _) => a
  let multiply = (a, _) => a
  let divide = (a, _) => a
  let remainder = (a, _) => a
  let negate = a => a
}
"#;
    insta::assert_snapshot!(dump(&format!(
        r#"{types}let same = make("x") == make("y")
let shown = `${{[make("x")]}}`
let sum = make(1) + make(2)
let sorted = make(1) < make(2)
"#
    )));
    let right = dump(&format!(
        r#"{types}let same = make(1) == make(2)
let shown = `${{[make(1)]}}`
let lists = list(make("x")) == ["x"]
"#
    ));
    assert!(!right.contains("error"), "{right}");
}

#[test]
fn a_map_is_not_one_of_an_alias_with_its_own_hash() {
    // In the alias's file they fit each other, and the map kept its keys by
    // the `Hash` of the string: none was found by that of `name`.
    let types = r#"opaque type name = string
impl Eq for name = { let equal = (a, b) => String.toLowerCase(a) == String.toLowerCase(b) }
impl Hash for name = { let hash = a => hash(String.toLowerCase(a)) }
opaque type id = string
let named = (s: string): name => s
"#;
    insta::assert_snapshot!(dump(&format!(
        r#"{types}let ages: Map.t<name, int> = Map.fromEntries([("Ann", 30)])
let names: option<Set.t<name>> = Some(Set.fromArray(["Ann"]))
let pairs: Map.t<(name, int), int> = Map.fromEntries([(("Ann", 1), 30)])
"#
    )), @r#"
named: string => name
ages: Map.t<name, int>
names: option<Set.t<name>>
pairs: Map.t<(name, int), int>

error: mismatched types
 --> test.hex:6:30
  |
6 | let ages: Map.t<name, int> = Map.fromEntries([("Ann", 30)])
  |           ---------------- expected because of this annotation
  |                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ expected `Map.t<name, int>`, found `Map.t<string, int>`
  |
  = help: an `impl` of `Eq` or `Hash` can tell `name` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys

error: mismatched types
 --> test.hex:7:34
  |
7 | let names: option<Set.t<name>> = Some(Set.fromArray(["Ann"]))
  |            ------------------- expected because of this annotation
  |                                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ expected `option<Set.t<name>>`, found `option<Set.t<string>>`
  |
  = help: an `impl` of `Eq` or `Hash` can tell `name` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys

error: mismatched types
 --> test.hex:8:38
  |
8 | let pairs: Map.t<(name, int), int> = Map.fromEntries([(("Ann", 1), 30)])
  |            ----------------------- expected because of this annotation
  |                                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ expected `Map.t<(name, int), int>`, found `Map.t<(string, int), int>`
  |
  = help: an `impl` of `Eq` or `Hash` can tell `name` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys
"#);
    let right = dump(&format!(
        r#"{types}let ages: Map.t<name, int> = Map.fromEntries([(named("Ann"), 30)])
let ids: Map.t<id, name> = Map.fromEntries([("a", "Ann")])
let all: array<name> = ["Ann"]
let found = Map.get(ages, "ANN")
"#
    ));
    assert!(!right.contains("error"), "{right}");
}

#[test]
fn a_map_is_not_one_of_an_alias_through_a_trait_or_a_container() {
    // The keys of a map that a trait's operation gives, and an `impl Hash`
    // for a type that holds the alias, or that asks it for a trait of its
    // own: a key was looked for by another `Hash` than it was put in with.
    let types = r#"opaque type name = string
impl Eq for name = { let equal = (a, b) => String.toLowerCase(a) == String.toLowerCase(b) }
impl Hash for name = { let hash = a => hash(String.toLowerCase(a)) }
trait Source<'k> = { let all: self => Map.t<'k, int> }
type w = W(int)
impl Source<string> for w = { let all = _ => Map.fromEntries([("Ann", 1)]) }
let look = (k, x) => Map.get(Source.all(x), k)
opaque type low = string
type box<'a> = Box('a)
impl Eq for box<low> = { let equal = (_, _) => true }
impl Hash for box<low> = { let hash = _ => 1 }
opaque type short = string
trait Norm = { let norm: self => string }
impl Norm for string = { let norm = s => s }
impl Norm for short = { let norm = _ => "" }
type pair<'a> = Pair('a, 'a)
impl Eq for pair<'a> where 'a: Norm = { let equal = (_, _) => true }
impl Hash for pair<'a> where 'a: Norm = { let hash = p => switch p { | Pair(a, _) => hash(Norm.norm(a)) } }
opaque type plain = string
impl Show for plain = { let show = _ => "plain" }
"#;
    insta::assert_snapshot!(dump(&format!(
        r#"{types}let a = (k: name) => look(k, W(1))
let b = (m: Map.t<box<string>, int>): Map.t<box<low>, int> => m
let c = (m: Map.t<pair<string>, int>): Map.t<pair<short>, int> => m
"#
    )), @r#"
look: ('a, 'b) => option<int> where 'a: Eq, 'a: Hash, 'b: Source
a: name => option<int>
b: Map.t<box<string>, int> => Map.t<box<low>, int>
c: Map.t<pair<string>, int> => Map.t<pair<short>, int>

error: mismatched types
  --> test.hex:21:30
   |
21 | let a = (k: name) => look(k, W(1))
   |                      ---- the parameter's type comes from here
   |                              ^^^^ `w` implements `Source<string>`, and this needs `Source<name>`
   |
   = help: an `impl` of `Eq` or `Hash` can tell `name` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys

error: mismatched types
  --> test.hex:22:63
   |
22 | let b = (m: Map.t<box<string>, int>): Map.t<box<low>, int> => m
   |                                       -------------------- the return type is declared here
   |                                                               ^ expected `Map.t<box<low>, int>`, found `Map.t<box<string>, int>`
   |
   = help: an `impl` of `Eq` or `Hash` can tell `low` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys

error: mismatched types
  --> test.hex:23:67
   |
23 | let c = (m: Map.t<pair<string>, int>): Map.t<pair<short>, int> => m
   |                                        ----------------------- the return type is declared here
   |                                                                   ^ expected `Map.t<pair<short>, int>`, found `Map.t<pair<string>, int>`
   |
   = help: an `impl` of `Eq` or `Hash` can tell `short` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys
"#);
    let right = dump(&format!(
        r#"{types}let a = (k: plain) => look(k, W(1))
let b = (m: Map.t<string, int>): Map.t<plain, int> => m
type held<'a> = {{both: ('a, array<'a>)}}
let c = (m: Map.t<held<string>, int>): Map.t<held<plain>, int> => m
let d = (m: Map.t<option<string>, int>): Map.t<option<low>, int> => m
"#
    ));
    assert!(!right.contains("error"), "{right}");
}

#[test]
fn a_key_that_an_impl_looks_into_keeps_its_aliases_apart() {
    // An `impl Hash` for `box<string>` is not one for a `box<name>`, and one
    // that is for both may see which it is: the entries of the map were not
    // found by the other name.
    let types = r#"type box<'a> = {v: 'a}
impl Eq for box<string> = { let equal = (_, _) => true }
impl Hash for box<string> = { let hash = _ => 7 }
opaque type name = string
@noShow opaque type dark = string
type said<'a> = {v: 'a}
impl Eq for said<'a> where 'a: Show = { let equal = (a, b) => `${[a.v]}` == `${[b.v]}` }
impl Hash for said<'a> where 'a: Show = { let hash = a => hash(`${[a.v]}`) }
type index<'k> = {m: Map.t<said<'k>, int>}
opaque type own<'a> = 'a
impl Eq for own<'a> where 'a: Eq = { let equal = (_, _) => true }
impl Hash for own<'a> where 'a: Hash = { let hash = _ => 7 }
let owned = (a: 'a): own<'a> => a
"#;
    insta::assert_snapshot!(dump(&format!(
        r#"{types}let a = (m: Map.t<box<name>, int>): Map.t<box<string>, int> => m
let b = (m: Set.t<said<dark>>): Set.t<said<string>> => m
let c = (m: index<dark>): index<string> => m
let d = k => [Set.fromArray([k]), Set.fromArray([owned(k)])]
"#
    )), @r#"
owned: 'a => own<'a>
a: Map.t<box<name>, int> => Map.t<box<string>, int>
b: Set.t<said<dark>> => Set.t<said<string>>
c: index<dark> => index<string>
d: 'a => array<Set.t<'a>> where 'a: Eq, 'a: Hash

error: mismatched types
  --> test.hex:14:64
   |
14 | let a = (m: Map.t<box<name>, int>): Map.t<box<string>, int> => m
   |                                     ----------------------- the return type is declared here
   |                                                                ^ expected `Map.t<box<string>, int>`, found `Map.t<box<name>, int>`
   |
   = help: an `impl` of `Eq` or `Hash` can tell `name` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys

error: mismatched types
  --> test.hex:15:56
   |
15 | let b = (m: Set.t<said<dark>>): Set.t<said<string>> => m
   |                                 ------------------- the return type is declared here
   |                                                        ^ expected `Set.t<said<string>>`, found `Set.t<said<dark>>`
   |
   = help: an `impl` of `Eq` or `Hash` can tell `dark` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys

error: mismatched types
  --> test.hex:16:44
   |
16 | let c = (m: index<dark>): index<string> => m
   |                           ------------- the return type is declared here
   |                                            ^ expected `index<string>`, found `index<dark>`
   |
   = help: an `impl` of `Eq` or `Hash` can tell `dark` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys

error: mismatched types
  --> test.hex:17:35
   |
17 | let d = k => [Set.fromArray([k]), Set.fromArray([owned(k)])]
   |               ------------------ the first element sets the element type
   |                                   ^^^^^^^^^^^^^^^^^^^^^^^^^ expected `Set.t<'a>`, found `Set.t<own<'a>>`
   |
   = help: an `impl` of `Eq` or `Hash` can tell `own` from `'a`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys
"#);
}

#[test]
fn a_type_variable_that_no_caller_can_choose() {
    // The type of the function does not have the `'b` that a lambda in it
    // names, so nothing said what it was, and the compiler stopped with an
    // internal error. It is `unit`, as a type that nothing decides is.
    insta::assert_snapshot!(dump(
        r#"let first = (a: 'a): 'a => Iter.fromArray([])->Iter.reduce(a, (p: 'a, _: 'b) => p)
trait Named = { let name: self => string }
let named = (a: 'a): 'a =>
  Iter.fromArray([])->Iter.reduce(a, (p: 'a, q: 'b) where 'b: Named => {
    Console.log(Named.name(q))
    p
  })
"#
    ), @r#"
first: 'a => 'a
named: 'a => 'a

error: cannot tell which type this is
 --> test.hex:4:49
  |
4 |   Iter.fromArray([])->Iter.reduce(a, (p: 'a, q: 'b) where 'b: Named => {
  |                                                 ^^ this needs a type that implements `Named`, but nothing says which
  |
  = help: add a type annotation, such as `(a: int)` or `let x: float = ...`
"#);
}

#[test]
fn a_type_that_holds_a_map_keeps_the_type_of_its_keys() {
    // A map of strings became one of `name` through a record that holds it,
    // or a `SharedMap`: what a parameter is a key of was not looked for.
    let types = r#"opaque type name = string
impl Eq for name = { let equal = (a, b) => String.toLowerCase(a) == String.toLowerCase(b) }
impl Hash for name = { let hash = a => hash(String.toLowerCase(a)) }
type index<'v, 'k> = {m: Map.t<'k, 'v>, count: int}
type rec outer<'k> = One({i: index<int, 'k>}) | Two(() => outer<'k>)
"#;
    insta::assert_snapshot!(dump(&format!(
        r#"{types}let a = (x: index<int, string>): index<int, name> => x
let b = (x: outer<string>): outer<name> => x
let c = (x: SharedMap.t<string, int>): SharedMap.t<name, int> => x
"#
    )), @r#"
a: index<int, string> => index<int, name>
b: outer<string> => outer<name>
c: SharedMap.t<string, int> => SharedMap.t<name, int>

error: mismatched types
 --> test.hex:6:54
  |
6 | let a = (x: index<int, string>): index<int, name> => x
  |                                  ---------------- the return type is declared here
  |                                                      ^ expected `index<int, name>`, found `index<int, string>`
  |
  = help: an `impl` of `Eq` or `Hash` can tell `name` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys

error: mismatched types
 --> test.hex:7:44
  |
7 | let b = (x: outer<string>): outer<name> => x
  |                             ----------- the return type is declared here
  |                                            ^ expected `outer<name>`, found `outer<string>`
  |
  = help: an `impl` of `Eq` or `Hash` can tell `name` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys

error: mismatched types
 --> test.hex:8:66
  |
8 | let c = (x: SharedMap.t<string, int>): SharedMap.t<name, int> => x
  |                                        ---------------------- the return type is declared here
  |                                                                  ^ expected `SharedMap.t<name, int>`, found `SharedMap.t<string, int>`
  |
  = help: an `impl` of `Eq` or `Hash` can tell `name` from `string`, so in a key of a `Map` or a `Set` they are two types, in this file too; use one of them for all the keys
"#);
    let right = dump(&format!(
        r#"{types}let a = (x: index<string, int>): index<name, int> => x
let b = (x: array<string>): array<name> => x
"#
    ));
    assert!(!right.contains("error"), "{right}");
}

#[test]
fn an_own_ord_proves_no_eq() {
    // `Ord` asks for `Eq`, so a bound of `Ord` has both. But a type whose
    // own `Ord` is for all has `Eq` only where what it holds has: functions,
    // and a type with `@noEq`, were compared.
    insta::assert_snapshot!(dump(
        r#"type cell<'a> = Cell('a)
type two<'a, 'b> = Two('a, 'b)
impl Ord for cell<'f> = { let compare = (_, _) => 0 }
impl Show for two<'f, cell<(int => int)>> where 'f: Ord = {
  let show = q => switch q { | Two(a, _) => if a == a { "equal" } else { "not equal" } }
}
let f = (q: two<'x, 'x>): string where 'x: Show => `${q}`
"#
    ), @r#"
f: two<'x, 'x> => string where 'x: Show

error: cannot use `${}` on `two<'x, 'x>`
 --> test.hex:7:55
  |
7 | let f = (q: two<'x, 'x>): string where 'x: Show => `${q}`
  |                                                       ^ it contains `'x`, which does not implement `Ord`
  |
  = help: add `where 'x: Ord` to the function's signature
"#);
}

#[test]
fn an_alias_is_what_it_stands_for_where_it_is_expected() {
    // §9: in its own file an `opaque` alias is also the type it stands for,
    // and decides a constructor, a record and a function's parameters. The
    // same names in two types show that it does.
    let right = dump(
        r#"type user = {name: string, age: int}
type pet = {name: string, age: int}
type align = Center | Left
type text = Center | Bold
opaque type member = user
opaque type side = align
opaque type rule = user => bool
opaque type sides = array<align>
opaque type both = (align, int)
opaque type maybe = option<int>
opaque type res = result<user, string>
opaque type n = int
opaque type tagged<'tag, 'a> = 'a
let a: side = Center
let b: member = {name: "a", age: 1}
let c: rule = u => u.age > 18
let d: sides = [Center, Left]
let e: both = (Center, 1)
let f: res = Ok({name: "a", age: 1})
let g = (x: option<maybe>): maybe => x ?? Some(0)
let h = (~x: maybe=?, k: int) => (x ?? 0) + k
let rec m = (~x: maybe=?, k: int): int => if k == 0 { x ?? 0 } else { m(~x=k, k - 1) }
let i = (k: n) => {
  let mut t = 0
  for i in k downto 0 { t = t + i }
  t
}
let j = (x: 'a): tagged<'t, 'a> => x
let k = (x: side) => switch x { | Center => 1 | Left => 2 }
"#,
    );
    assert!(!right.contains("error"), "{right}");
    // An alias has no derives, so none is advised.
    insta::assert_snapshot!(dump(
        r#"@deriving(Json)
type align = Center | Left
opaque type side = align
@deriving(Json)
type t = {s: side}
"#
    ), @r#"
error: field `s` of `t` is a `side`, which has no `Json.Codec`
 --> test.hex:5:11
  |
4 | @deriving(Json)
  |           ---- `@deriving(Json)` asks it of every field
5 | type t = {s: side}
  |           ^ `side` does not implement `Json.Codec`
  |
  = help: implement it with `impl Codec for side = { ... }`, or give `s` a type that has it
"#);
}

#[test]
fn an_impl_for_what_a_type_holds_is_named() {
    // `impl Eq` is for some pairs only, and the error for an array of pairs
    // did not say which trait it is.
    insta::assert_snapshot!(dump(
        r#"type pair<'a, 'b> = {l: 'a, r: 'b}
impl Eq for pair<'b, pair<array<'b>, 'a>> where 'a: Eq = { let equal = (_, _) => true }
let one = (q: pair<'y, 'x>): bool where 'x: Eq, 'y: Eq => q == q
let many = (q: array<pair<'y, 'x>>): bool where 'x: Eq, 'y: Eq => q == q
"#
    ), @r#"
one: pair<'y, 'x> => bool where 'y: Eq, 'x: Eq
many: array<pair<'y, 'x>> => bool where 'y: Eq, 'x: Eq

error: cannot use `==` on `pair<'y, 'x>`
 --> test.hex:3:59
  |
3 | let one = (q: pair<'y, 'x>): bool where 'x: Eq, 'y: Eq => q == q
  |                                                           ^ an `impl` of `Eq` is for only some of the types that this can be
  |
  = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for

error: cannot use `==` on `array<pair<'y, 'x>>`
 --> test.hex:4:67
  |
4 | let many = (q: array<pair<'y, 'x>>): bool where 'x: Eq, 'y: Eq => q == q
  |                                                                   ^ an `impl` of `Eq` is for only some of the types that one in this can be
  |
  = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for
"#);
}

#[test]
fn a_switch_on_128_bits_says_what_it_misses() {
    // Its size does not fit in an `i128`: a compiler with overflow checks
    // stopped, and another took the type for a small one.
    insta::assert_snapshot!(dump(
        "let a = (n: i128) => switch n {
| 0i128 => 0
}
let b = (n: u128) => switch n {
| 0u128..5u128 => 0
}
"
    ));
}

#[test]
fn nothing_leaves_from_the_default_of_a_parameter() {
    // It was checked as part of the function around, and ran in the function
    // itself: a string was read as an array, and the program crashed.
    insta::assert_snapshot!(dump(
        r#"let outer = (found: option<int>, e: result<int, string>): result<string, string> => {
  let first = (~k: int=switch found { | Some(q) => q | None => return Ok("early") }, x: int) => [k, x]
  let second = (~k: int=try e, x: int): result<int, string> => Ok(k + x)
  for i in 1 to 3 {
    let third = (~k: int=if i > 1 { break } else { 1 }, x: int) => k + x
    let _ = (first(1), second(1), third(1))
  }
  Ok("end")
}
"#
    ));
    // Inside a function in the default, they leave that one.
    let right = dump(
        r#"let f = (~pick=(xs: array<int>) => {
  for x in xs { if x > 1 { return x } }
  0
}, xs: array<int>) => pick(xs)
"#,
    );
    assert!(!right.contains("error"), "{right}");
}

#[test]
fn no_loop_is_left_from_the_condition_of_a_while() {
    // The checker took it for the loop around, and the program left the
    // `while`. The head of a `for` runs once, in the loop around.
    insta::assert_snapshot!(dump(
        r#"let f = () => {
  for k in 1 to 2 {
    while if k == 1 { break } else { false } { () }
    while { continue } { () }
    for _ in 1 to if k == 1 { break } else { 0 } { () }
  }
}
"#
    ));
}

#[test]
fn shared_modify_is_only_called() {
    // Its closure gives back a value beside the new one, which a function
    // value has no place for: `m(s, f)` read a number as an address.
    insta::assert_snapshot!(dump(
        r#"let s = Shared.make([1])
let m = Shared.modify
let given = Shared.modify(s, ...)
let later = Shared.modify(s, _)
let set = (mut v: array<int>) => {
  v = [2]
  1
}
let apply = (f, x) => f(x, set)
let passed = apply(Shared.modify, s)
let right = s->Shared.modify((mut v) => {
  v = [2]
  1
})
"#
    ));
}

#[test]
fn a_panic_with_an_argument_left_out_does_not_diverge() {
    // It only makes a function, so the name was read without a value.
    insta::assert_snapshot!(dump(
        r#"let show = (found: option<array<string>>): int => {
  let Some(a) = found else { panic(_) }
  let Some(b) = found else { panic(...) }
  let Some(c) = found else { panic("none") }
  a->Array.length + b->Array.length + c->Array.length
}
"#
    ));
}

#[test]
fn a_local_function_that_reads_what_changes_is_not_generic() {
    // An internal error, where the variable of the type is written in the
    // function and not in an annotation of the `let`.
    insta::assert_snapshot!(dump(
        r#"let f = () => {
  let mut n = 1
  let count = (xs: array<'b>): int => n + xs->Array.length
  let rec down = (xs: array<'c>, k: int): int => if k == 0 { n } else { down(xs, k - 1) }
  let mut same = (x: 'd): 'd => x
  n = 2
  same = x => x
  (count([1]), down([1], 2), same(1))
}
"#
    ));
    let right = dump(
        r#"let f = () => {
  let n = 1
  let count = (xs: array<'b>): int => n + xs->Array.length
  count([1]) + count(["a"])
}
"#,
    );
    assert!(!right.contains("error"), "{right}");
}

#[test]
fn a_computed_value_of_an_impl_is_not_generic() {
    // An internal error: a value is computed once, and this one would have
    // to be at each type the `impl` is used with.
    insta::assert_snapshot!(dump(
        r#"trait Zero = { let zero: self }
type page<'a> = {items: array<'a>, n: int}
let start = () => 3
impl Zero for page<'a> = {
  let zero: page<'a> = {
    let n = start()
    {items: [], n}
  }
}
impl Zero for int = { let zero = start() }
derive Zero for record where 'field: Zero = {
  let zero = Fields.build(_ => Zero.zero)
}
"#
    ));
}

#[test]
fn alternatives_inside_alternatives_have_one_type() {
    insta::assert_snapshot!(dump(
        "type t2 = E(int, int) | F\n\
         type t = A(int) | B(int) | C(string) | D(t2)\n\
         let bad = (v: t) => switch v {\n| A(x) | (B(x) | C(x)) => x\n| D(_) => 0\n}\n\
         let missing = (v: t) => switch v {\n| A(x) | (B(x) | C(_)) => x\n| D(_) => 0\n}\n"
    ), @r#"
bad: t => int
missing: t => int

error: `x` is not bound in every alternative
 --> test.hex:8:13
  |
8 | | A(x) | (B(x) | C(_)) => x
  |             ^ bound here
  |                  ---- `x` is missing here
  |
  = help: every alternative of `|` must bind the same names

error: mismatched types
 --> test.hex:4:20
  |
4 | | A(x) | (B(x) | C(x)) => x
  |                    ^ expected `int`, found `string`
  |                    - every alternative must give it one type
"#);
}

#[test]
fn a_variable_is_one_type_where_two_impls_are_compared() {
    // `pair<'a, 'a>` is no `pair<int, string>`, and no type is a box of
    // itself, so each type has one `impl` at most. One that is still open
    // can have either, unless it says that both parts are one type.
    let types = "type pair<'a, 'b> = {a: 'a, b: 'b}\n\
         type box<'a> = Box('a)\n\
         trait Named = { let label: self => string }\n";
    insta::assert_snapshot!(dump(&format!(
        "{types}\
         impl Named for pair<'a, 'a> = {{ let label = _ => \"same\" }}\n\
         impl Named for pair<int, string> = {{ let label = _ => \"mixed\" }}\n\
         impl Named for ('a, box<'a>) = {{ let label = _ => \"deeper\" }}\n\
         impl Named for ('b, 'b) = {{ let label = _ => \"as deep\" }}\n\
         let twice = x => Named.label({{a: x, b: x}})\n\
         @deriving(From)\n\
         type failure<'a> = Plain('a) | Boxed(box<'a>)\n"
    )), @"twice: 'a => string");
    insta::assert_snapshot!(dump(&format!(
        "{types}\
         impl Named for pair<'a, 'a> = {{ let label = _ => \"same\" }}\n\
         impl Named for pair<int, int> = {{ let label = _ => \"ints\" }}\n\
         impl Named for ('a, box<'b>) = {{ let label = _ => \"right\" }}\n\
         impl Named for (box<'a>, 'b) = {{ let label = _ => \"left\" }}\n\
         trait Apart = {{ let apart: self => string }}\n\
         impl Apart for pair<'a, 'a> = {{ let apart = _ => \"same\" }}\n\
         impl Apart for pair<int, string> = {{ let apart = _ => \"mixed\" }}\n\
         let open_ = (x, y) => Apart.apart({{a: x, b: y}})\n\
         let neither = Apart.apart({{a: 1, b: 2.0}})\n\
         @deriving(From)\n\
         type failure<'a, 'b> = Plain('a) | Boxed(box<'b>)\n"
    )), @r#"
open_: ('a, 'b) => string
neither: string

error: `Named` is implemented twice for `pair<int, int>`
 --> test.hex:5:6
  |
4 | impl Named for pair<'a, 'a> = { let label = _ => "same" }
  |      ----- first implemented here
5 | impl Named for pair<int, int> = { let label = _ => "ints" }
  |      ^^^^^ implemented again here
  |
  = help: remove one of them: a program has one `impl` of a trait for a type

error: `Named` is implemented twice for `(box<'a>, 'b)`
 --> test.hex:7:6
  |
6 | impl Named for ('a, box<'b>) = { let label = _ => "right" }
  |      ----- first implemented here
7 | impl Named for (box<'a>, 'b) = { let label = _ => "left" }
  |      ^^^^^ implemented again here
  |
  = help: remove one of them: a program has one `impl` of a trait for a type

error: cannot tell which `impl` of `Apart` this needs
  --> test.hex:11:35
   |
11 | let open_ = (x, y) => Apart.apart({a: x, b: y})
   |                                   ^^^^^^^^^^^^ `pair<'a, 'b>` is not known well enough
   |
   = help: add a type annotation, such as `let xs: array<int> = ...`

error: `pair<int, float>` does not implement `Apart`
  --> test.hex:12:27
   |
12 | let neither = Apart.apart({a: 1, b: 2.0})
   |               ----------- the parameter's type comes from here
   |                           ^^^^^^^^^^^^^^ expected a type that implements `Apart`, found `pair<int, float>`
   |
   = help: write `impl Apart for pair<int, float> = { ... }` next to `Apart` or to the type

error: `Plain` and `Boxed` can wrap the same type
  --> test.hex:14:36
   |
14 | type failure<'a, 'b> = Plain('a) | Boxed(box<'b>)
   |                        ----- this wraps `'a`
   |                                    ^^^^^ this wraps `box<'b>`
   |
   = help: `@deriving(From)` needs one constructor per error type, so `try` knows which to use, whatever the type arguments are; wrap one of them in a type of its own, or remove `From` and convert with `switch`
"#);
}

#[test]
fn heads_of_impls_know_the_types_of_their_file() {
    // They are read before the types are declared, and an alias of the
    // file was a type of its own there.
    insta::assert_snapshot!(dump(
        "type id = int\n\
         type box<'a> = Box('a)\n\
         type ints = box<int>\n\
         trait Named = { let named: self => string }\n\
         impl Named for id = { let named = _ => \"id\" }\n\
         impl Named for int = { let named = _ => \"int\" }\n\
         impl Named for ints = { let named = _ => \"ints\" }\n\
         impl Named for box<int> = { let named = _ => \"box\" }\n\
         impl Show for id = { let show = _ => \"id\" }\n\
         impl Eq for box = { let equal = (_, _) => true }\n"
    ), @r#"
error: `Named` is implemented twice for `int`
 --> test.hex:6:6
  |
5 | impl Named for id = { let named = _ => "id" }
  |      ----- first implemented here
6 | impl Named for int = { let named = _ => "int" }
  |      ^^^^^ implemented again here
  |
  = help: remove one of them: a program has one `impl` of a trait for a type

error: `Named` is implemented twice for `box<int>`
 --> test.hex:8:6
  |
7 | impl Named for ints = { let named = _ => "ints" }
  |      ----- first implemented here
8 | impl Named for box<int> = { let named = _ => "box" }
  |      ^^^^^ implemented again here
  |
  = help: remove one of them: a program has one `impl` of a trait for a type

error: a program cannot implement `Show` for `int`
 --> test.hex:9:6
  |
9 | impl Show for id = { let show = _ => "id" }
  |      ^^^^ `Show` and `int` both come with Hex
  |
  = help: wrap it in a type of your own, as in `type wrapped = Wrapped(int)`, and implement `Show` for that

error: `box` takes 1 type argument, but 0 were given
  --> test.hex:10:13
   |
10 | impl Eq for box = { let equal = (_, _) => true }
   |             ^^^ wrong number of type arguments
   |
   = help: write `box<'a>`
"#);
}

#[test]
fn from_is_not_derived_of_payloads_that_can_be_one_type() {
    insta::assert_snapshot!(dump(
        "@deriving(From)\n\
         type failure<'a, 'b> = Name('a) | Bad('b) | Both('a, 'b)\n\
         @deriving(From)\n\
         type listed<'a> = Many(array<'a>) | Names(array<string>) | One(string)\n\
         @deriving(From)\n\
         type fine<'a> = Item(array<'a>) | Pair(('a, 'a)) | Text(string)\n"
    ), @r#"
error: `Name` and `Bad` can wrap the same type
 --> test.hex:2:35
  |
2 | type failure<'a, 'b> = Name('a) | Bad('b) | Both('a, 'b)
  |                        ---- this wraps `'a`
  |                                   ^^^ this wraps `'b`
  |
  = help: `@deriving(From)` needs one constructor per error type, so `try` knows which to use, whatever the type arguments are; wrap one of them in a type of its own, or remove `From` and convert with `switch`

error: `Many` and `Names` can wrap the same type
 --> test.hex:4:37
  |
4 | type listed<'a> = Many(array<'a>) | Names(array<string>) | One(string)
  |                   ---- this wraps `array<'a>`
  |                                     ^^^^^ this wraps `array<string>`
  |
  = help: `@deriving(From)` needs one constructor per error type, so `try` knows which to use, whatever the type arguments are; wrap one of them in a type of its own, or remove `From` and convert with `switch`
"#);
}

#[test]
fn chars_have_no_surrogates() {
    insta::assert_snapshot!(dump(
        "let all = (c: char) => switch c {\n\
         | '\\u{0}'..'\\u{D7FF}' => 1\n| '\\u{E000}'..'\\u{10FFFF}' => 2\n}\n\
         let some = (c: char) => switch c {\n\
         | '\\u{0}'..'\\u{D7FE}' => 1\n| '\\u{E001}'..'\\u{10FFFF}' => 2\n}\n\
         let floats = (x: f32) => switch x {\n\
         | 0.1f32 => 1\n| 0.100000001f32 => 2\n| _ => 3\n}\n"
    ), @r#"
all: char => int
some: char => int
floats: f32 => int

error: `switch` does not handle every case
 --> test.hex:5:32
  |
5 | let some = (c: char) => switch c {
  |                                ^ missing case: `'\u{d7ff}'..'\u{e000}'`
  |
  = help: add a case for each, or `| _ => ...` for everything else

warning: unreachable case
  --> test.hex:11:3
   |
11 | | 0.100000001f32 => 2
   |   ^^^^^^^^^^^^^^ the cases above already match every value this matches
   |
   = help: remove it, or move it above the cases that cover it
"#);
}

#[test]
fn a_type_with_an_eq_for_some_is_a_key_only_with_a_hash_for_them() {
    // `count` was taken because `box<string>` has a `Hash`, and `box<int>`,
    // whose own `Eq` says that two are equal, was then hashed by its fields.
    insta::assert_snapshot!(dump(
        r#"type box<'a> = {v: 'a, n: int}
type holder<'a> = {h: array<box<'a>>}
impl Eq for box<int> = { let equal = (a, b) => a.v == b.v }
impl Hash for box<string> = { let hash = b => b.v->hash }
impl Ord for box<string> = { let compare = (a, b) => compare(a.v, b.v) }

let same = (a, b) => {v: a, n: 1} == {v: b, n: 2}
let count = (a, b) => Set.fromArray([{v: a, n: 1}, {v: b, n: 2}])->Set.size
let held = a => Set.fromArray([{h: [{v: a, n: 1}]}])->Set.size
let less = (a, b) => {v: a, n: 1} < {v: b, n: 2}
let strings = (a: string) => Set.fromArray([{v: a, n: 1}])->Set.size
"#
    ), @r#"
same: ('a, 'a) => bool where 'a: Eq
count: ('a, 'a) => int where 'a: Eq
held: 'a => int where 'a: Eq, 'a: Hash
less: ('a, 'a) => bool where 'a: Eq
strings: string => int

error: `box<'a>` does not implement `Hash`
 --> test.hex:8:37
  |
8 | let count = (a, b) => Set.fromArray([{v: a, n: 1}, {v: b, n: 2}])->Set.size
  |                       ------------- the parameter's type comes from here
  |                                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ this needs `box<'a>` to implement `Hash`
  |
  = help: `box<'a>` has its own `Eq`, so it needs its own `Hash` too: write `impl Hash for box<'a> = { ... }` next to the type

error: `box<'a>` does not implement `Hash`
 --> test.hex:9:31
  |
9 | let held = a => Set.fromArray([{h: [{v: a, n: 1}]}])->Set.size
  |                 ------------- the parameter's type comes from here
  |                               ^^^^^^^^^^^^^^^^^^^^^ this needs `box<'a>` to implement `Hash`
  |
  = help: `box<'a>` has its own `Eq`, so it needs its own `Hash` too: write `impl Hash for box<'a> = { ... }` next to the type

error: cannot use `<` on `box<'a>`
  --> test.hex:10:22
   |
10 | let less = (a, b) => {v: a, n: 1} < {v: b, n: 2}
   |                      ^^^^^^^^^^^^ `box<'a>` does not implement `Ord`
   |                                   - `<` needs `Ord`
   |
   = help: `box<'a>` has its own `Eq`, so it needs its own `Ord` too: write `impl Ord for box<'a> = { ... }` next to the type
"#);
}

#[test]
fn an_impl_for_some_asks_no_more_of_generic_code() {
    // `box<wrap<'b>>` needs `'b: Eq`, which the `Eq` of `wrap` does not ask
    // for: `same` is for boxes of a `wrap` alone, and not for functions in
    // one. `label` says as much of `'b` as the `impl` asks.
    insta::assert_snapshot!(dump(
        r#"type wrap<'a> = {w: 'a}
type box<'a> = {v: 'a}
impl Eq for wrap<'x> = { let equal = (_, _) => true }
impl Eq for box<wrap<'b>> where 'b: Eq = { let equal = (a, b) => a.v.w == b.v.w }
impl Show for box<wrap<'b>> where 'b: Show = { let show = x => `${x.v.w}` }

let label = x => `${{v: x}}`
let labelled = (x: 'a): string where 'a: Show => `${{v: x}}`
let same = (a, b) => {v: a} == {v: b}
let wrong = same({w: () => 1}, {w: () => 2})
"#
    ), @r#"
label: 'a => string where 'a: Show
labelled: 'a => string where 'a: Show
same: (wrap<'a>, wrap<'a>) => bool where 'a: Eq
wrong: bool

error: `() => int` does not implement `Eq`
  --> test.hex:10:22
   |
 1 | type wrap<'a> = {w: 'a}
   |                  - the field's type is declared here
...
10 | let wrong = same({w: () => 1}, {w: () => 2})
   |                      ^^^^^^^ expected a type that implements `Eq`, found `() => int`
   |
   = help: functions cannot be compared or hashed; compare their results instead
"#);
}

#[test]
fn a_where_bounds_a_variable_of_the_traits_argument() {
    // The `'b` of `impl From<array<'b>> for keyed` is a variable of the
    // `impl` as well, and what its `where` asks is asked where it is used.
    insta::assert_snapshot!(dump(
        r#"trait Key = { let key: self => string }
impl Key for int = { let key = n => `${n}` }

type keyed = Keyed(string)
impl From<array<'b>> for keyed where 'b: Key = {
  let from = xs => Keyed(xs->Array.map(Key.key)->Array.join(","))
}
impl From<option<'b>> for keyed where 'c: Key = { let from = _ => Keyed("") }

let ints = (r: result<int, array<int>>): result<int, keyed> => Ok(try r)
let texts = (r: result<int, array<string>>): result<int, keyed> => Ok(try r)
"#
    ), @r#"
ints: result<int, array<int>> => result<int, keyed>
texts: result<int, array<string>> => result<int, keyed>

error: `'c` is not a variable of this `impl`
 --> test.hex:8:39
  |
8 | impl From<option<'b>> for keyed where 'c: Key = { let from = _ => Keyed("") }
  |                                       ^^ not in the type after `for`, nor in the trait's arguments
  |
  = help: bound a variable that the `impl` has, or remove `'c` from `where`

error: `try` cannot turn `array<string>` into `keyed`
  --> test.hex:11:71
   |
11 | let texts = (r: result<int, array<string>>): result<int, keyed> => Ok(try r)
   |                                              ------------------ the function returns errors of type `keyed`
   |                                                                       ^^^^^ the error here is `array<string>`
   |
   = help: add `@deriving(From)` to `keyed` with a constructor that wraps `array<string>`, or convert the error with `switch`
"#);
}

#[test]
fn an_impl_for_some_of_a_type_is_not_for_all_of_it() {
    // `two<'x, 'y>` is not always a `two<int, 'i>`: the code of its `impl`
    // may not run on another, nor without what its `where` asks for. Only a
    // missing built-in trait was reported, and every other reason was taken
    // for a yes.
    insta::assert_snapshot!(dump(
        r#"type two<'a, 'b> = Two('a, 'b)
type box<'a> = Box('a)
trait Tag = { let tag: self => string }
impl Tag for int = { let tag = n => `${n}` }
impl Hash for box<'a> where 'a: Tag = {
  let hash = b => switch b { | Box(x) => String.length(Tag.tag(x)) }
}
impl Show for two<int, 'i> where 'i: Hash = {
  let show = q => switch q { | Two(_, i) => `${hash(i)}` }
}

let shown = (q: two<'x, 'y>): string where 'x: Show, 'y: Show => `${q}`
let nested = (q: two<'x, box<'y>>): string where 'x: Show, 'y: Show, 'y: Hash => `${q}`
let untagged = `${hash(Box("text"))}`
let asked = (q: two<'x, 'y>): string where 'x: Show, 'y: Show, 'y: Hash => `${q}`
let known = (q: two<int, box<'y>>): string where 'y: Tag => `${q}`
"#
    ), @r#"
shown: two<'x, 'y> => string where 'x: Show, 'y: Show
nested: two<'x, box<'y>> => string where 'x: Show, 'y: Hash, 'y: Show
untagged: string
asked: two<'x, 'y> => string where 'x: Show, 'y: Hash, 'y: Show
known: two<int, box<'y>> => string where 'y: Tag

error: cannot use `${}` on `two<'x, 'y>`
  --> test.hex:12:69
   |
12 | let shown = (q: two<'x, 'y>): string where 'x: Show, 'y: Show => `${q}`
   |                                                                     ^ an `impl` of `Show` is for only some of the types that this can be
   |
   = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for

error: cannot use `${}` on `two<'x, box<'y>>`
  --> test.hex:13:85
   |
13 | let nested = (q: two<'x, box<'y>>): string where 'x: Show, 'y: Show, 'y: Hash => `${q}`
   |                                                                                     ^ an `impl` of `Show` is for only some of the types that this can be
   |
   = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for

error: `string` does not implement `Tag`
  --> test.hex:14:24
   |
14 | let untagged = `${hash(Box("text"))}`
   |                   ---- the parameter's type comes from here
   |                        ^^^^^^^^^^^ this needs `string` to implement `Tag`
   |
   = help: write `impl Tag for string = { ... }` next to `Tag`
"#);
}

#[test]
fn an_impl_of_iterable_for_some_of_a_type() {
    // `for` took the `impl` for `two<int, 'b>` for any `two`, and the
    // elements for values of any type.
    insta::assert_snapshot!(dump(
        r#"type two<'a, 'b> = Two('a, array<'b>)
trait Tag = { let tag: self => string }
type tagged<'a> = Tagged(array<'a>)
impl Iterable<'b> for two<int, 'b> = {
  let toArray = q => switch q { | Two(_, xs) => xs }
}
impl Iterable<'a> for tagged<'a> where 'a: Tag = {
  let toArray = q => switch q { | Tagged(xs) => xs }
}

let sum = (q: two<'x, 'y>): int => {
  let mut n = 0
  for x in q { n = n + x }
  n
}
let right = (q: two<int, int>): int => {
  let mut n = 0
  for x in q { n = n + x }
  n
}
let untagged = (q: tagged<'z>): int => {
  let mut n = 0
  for _ in q { n = n + 1 }
  n
}
let texts = (q: tagged<string>): int => {
  let mut n = 0
  for _ in q { n = n + 1 }
  n
}
"#
    ), @r#"
sum: two<'x, 'y> => int
right: two<int, int> => int
untagged: tagged<'z> => int
texts: tagged<string> => int

error: `for` cannot loop over this value
  --> test.hex:13:12
   |
13 |   for x in q { n = n + x }
   |            ^ this is `two<'x, 'y>`, and its `impl Iterable` is for only some of these types
   |
   = help: write the type that the `impl` is for, or an `impl` for all of them

error: `for` cannot loop over this value
  --> test.hex:23:12
   |
23 |   for _ in q { n = n + 1 }
   |            ^ its `impl Iterable` needs `'z` to implement `Tag`
   |
   = help: add `where 'z: Tag` to the function's signature

error: `for` cannot loop over this value
  --> test.hex:28:12
   |
28 |   for _ in q { n = n + 1 }
   |            ^ its `impl Iterable` needs `string` to implement `Tag`
   |
   = help: write `impl Tag for string = { ... }`
"#);
}

#[test]
fn what_one_impl_was_found_to_have_says_nothing_of_the_next() {
    // The first `impl Show` asks for `Hash` of `w<'x>`, which has it, as
    // `'x` has `Num`. The second asks for that of `w<'y>`, whose variables
    // had the same numbers, so the answer of the first was given again.
    insta::assert_snapshot!(dump(
        r#"type cell<'a> = Cell('a)
type box<'a> = Box('a)
type w<'a> = W(box<'a>)
type quad<'a, 'b, 'c, 'd> = Quad('a, 'b, 'c, 'd)

impl Num for cell<'a> where 'a: Num = {
  let add = (a, b) => switch (a, b) { | (Cell(x), Cell(y)) => Cell(x + y) }
  let subtract = (a, _) => a
  let multiply = (a, _) => a
  let divide = (a, _) => a
  let remainder = (a, _) => a
  let negate = a => a
}
impl Hash for box<'a> where 'a: Num = {
  let hash = b => switch b { | Box(x) => {
    let _ = x + x
    1 } }
}
impl Show for quad<cell<'f>, int, 'h, 'i> where 'h: Hash = {
  let show = q => switch q { | Quad(_, _, h, _) => `one ${hash(h)}` }
}
impl Show for quad<int, cell<'f>, 'h, 'i> where 'i: Hash = {
  let show = q => switch q { | Quad(_, _, _, i) => `two ${hash(i)}` }
}
let f = (q: quad<'x, 'y, w<'x>, w<'y>>): string where 'x: Show, 'x: Hash, 'x: Num, 'y: Show, 'y: Hash => `${q}`
"#
    ), @r#"
f: quad<'x, 'y, w<'x>, w<'y>> => string where 'x: Hash, 'x: Show, 'x: Num, 'y: Hash, 'y: Show

error: cannot use `${}` on `quad<'x, 'y, w<'x>, w<'y>>`
  --> test.hex:25:109
   |
25 | let f = (q: quad<'x, 'y, w<'x>, w<'y>>): string where 'x: Show, 'x: Hash, 'x: Num, 'y: Show, 'y: Hash => `${q}`
   |                                                                                                             ^ an `impl` of `Show` is for only some of the types that this can be
   |
   = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for
"#);
}

#[test]
fn an_eq_for_some_of_a_type_takes_the_order_of_those_alone() {
    // `box<int>` has the structural `Ord`, also inside another type;
    // `box<string>` has an `Eq` of its own and no `Ord`.
    insta::assert_snapshot!(dump(
        r#"type box<'a> = Box('a)
type holds = {b: box<string>, n: int}
type wrap<'a> = Wrap(box<'a>)
type deep<'a> = Deep(wrap<'a>, int)
impl Eq for box<string> = { let equal = (_, _) => true }
let a = (x: holds, y: holds) => x < y
let b = (x: wrap<string>, y: wrap<string>) => x < y
let c = (x: wrap<'a>, y: wrap<'a>): bool where 'a: Ord => x < y
let d = (x: deep<string>, y: deep<string>) => x < y
let e = (x: deep<int>, y: deep<int>) => x < y
let f = (x: deep<string>, y: deep<string>) => x == y
let g = (x: array<(wrap<string>, int)>, y) => x < y
let h = (x: deep<string>) => hash(x)
let i = (m: Map.t<deep<string>, int>) => m->Map.size
"#
    ), @r#"
a: (holds, holds) => bool
b: (wrap<string>, wrap<string>) => bool
c: (wrap<'a>, wrap<'a>) => bool where 'a: Ord
d: (deep<string>, deep<string>) => bool
e: (deep<int>, deep<int>) => bool
f: (deep<string>, deep<string>) => bool
g: (array<(wrap<string>, int)>, 'a) => bool
h: deep<string> => int
i: Map.t<deep<string>, int> => int

error: cannot use `<` on `holds`
 --> test.hex:6:33
  |
6 | let a = (x: holds, y: holds) => x < y
  |                                 ^ `holds` does not implement `Ord`
  |                                   - `<` needs `Ord`
  |
  = help: `holds` holds `box`, which has its own `Eq` but no `Ord` to go with it: write `impl Ord for box = { ... }`, or for `holds`

error: cannot use `<` on `wrap<string>`
 --> test.hex:7:47
  |
7 | let b = (x: wrap<string>, y: wrap<string>) => x < y
  |                                               ^ it contains `box<string>`, which does not implement `Ord`
  |                                                 - `<` needs `Ord`
  |
  = help: `box<string>` has its own `Eq`, so it needs its own `Ord` too: write `impl Ord for box<string> = { ... }` next to the type

error: cannot use `<` on `wrap<'a>`
 --> test.hex:8:59
  |
8 | let c = (x: wrap<'a>, y: wrap<'a>): bool where 'a: Ord => x < y
  |                                                           ^ it contains `box<'a>`, which does not implement `Ord`
  |                                                             - `<` needs `Ord`
  |
  = help: `box<'a>` has its own `Eq`, so it needs its own `Ord` too: write `impl Ord for box<'a> = { ... }` next to the type

error: cannot use `<` on `deep<string>`
 --> test.hex:9:47
  |
9 | let d = (x: deep<string>, y: deep<string>) => x < y
  |                                               ^ it contains `box<string>`, which does not implement `Ord`
  |                                                 - `<` needs `Ord`
  |
  = help: `box<string>` has its own `Eq`, so it needs its own `Ord` too: write `impl Ord for box<string> = { ... }` next to the type

error: cannot use `<` on `array<(wrap<string>, int)>`
  --> test.hex:12:47
   |
12 | let g = (x: array<(wrap<string>, int)>, y) => x < y
   |                                               ^ it contains `box<string>`, which does not implement `Ord`
   |                                                 - `<` needs `Ord`
   |
   = help: `box<string>` has its own `Eq`, so it needs its own `Ord` too: write `impl Ord for box<string> = { ... }` next to the type

error: `box<string>` does not implement `Hash`
  --> test.hex:13:35
   |
13 | let h = (x: deep<string>) => hash(x)
   |                              ---- the parameter's type comes from here
   |                                   ^ this needs `box<string>` to implement `Hash`
   |
   = help: `box<string>` has its own `Eq`, so it needs its own `Hash` too: write `impl Hash for box<string> = { ... }` next to the type
"#);
}

#[test]
fn what_holds_for_some_of_a_type_is_not_known_of_all() {
    // `'y` was taken for a `p<'q>` with `'q: Num`, the only type the first
    // `impl` is for, and then had `Hash`: a `p<string>` was added to itself.
    // `p` has no `impl`, so `g` is right.
    insta::assert_snapshot!(dump(
        r#"type p<'q> = P('q)
type box<'a> = Box('a)
type two<'a, 'b> = Two('a, 'b)
impl Hash for box<p<'q>> where 'q: Num = {
  let hash = b => switch b { | Box(P(x)) => {
    let _ = x + x
    1 } }
}
impl Show for two<int, 'i> where 'i: Hash = {
  let show = q => switch q { | Two(_, i) => `${hash(i)}` }
}
let f = (q: two<'x, box<'y>>): string where 'x: Show, 'y: Show, 'y: Hash => `${q}`
let g = (q: two<'x, p<'y>>): string where 'x: Show, 'y: Show, 'y: Hash => `${q}`
"#
    ), @r#"
f: two<'x, box<'y>> => string where 'x: Show, 'y: Hash, 'y: Show
g: two<'x, p<'y>> => string where 'x: Show, 'y: Hash, 'y: Show

error: cannot use `${}` on `two<'x, box<'y>>`
  --> test.hex:12:80
   |
12 | let f = (q: two<'x, box<'y>>): string where 'x: Show, 'y: Show, 'y: Hash => `${q}`
   |                                                                                ^ an `impl` of `Show` is for only some of the types that this can be
   |
   = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for
"#);
}

#[test]
fn a_trait_that_narrows_a_variable_says_nothing_of_all_types() {
    // A `box` with a `Show` or `Hash` or `Tag` of its own for some types says
    // nothing of what `'f` can be, unless there is only one.
    insta::assert_snapshot!(dump(
        r#"type p<'q> = P('q)
type box<'a> = Box('a)
type two<'a, 'b> = Two('a, 'b)
impl Num for p<'q> = {
  let add = (a, _) => a
  let subtract = (a, _) => a
  let multiply = (a, _) => a
  let divide = (a, _) => a
  let remainder = (a, _) => a
  let negate = a => a
}
impl Show for box<p<'q>> where 'q: Num = { let show = _ => "box" }
impl Show for two<box<'f>, int> where 'f: Num = {
  let show = q => switch q { | Two(Box(x), _) => {
    let _ = x + x
    "sum" } }
}
let f = (q: two<'x, 'y>): string where 'x: Show, 'y: Show => `${q}`
type case<'a> = Case('a)
impl Eq for case<string> = { let equal = (_, _) => true }
impl Show for two<case<'f>, string> where 'f: Num = { let show = _ => "sum" }
let g = (q: two<'x, string>): string where 'x: Show, 'x: Hash => `${q}`
trait Tag = { let tag: self => string }
type tagged<'a> = Tagged('a)
impl Tag for tagged<int> = { let tag = _ => "int" }
impl Tag for tagged<string> = { let tag = _ => "string" }
impl Show for two<tagged<'f>, bool> where 'f: Num = { let show = _ => "sum" }
let h = (q: two<'x, bool>): string where 'x: Show, 'x: Tag => `${q}`
type one<'a> = One('a)
impl Tag for one<int> = { let tag = _ => "int" }
impl Show for two<one<'f>, float> where 'f: Num = { let show = _ => "sum" }
let right = (q: two<'x, float>): string where 'x: Show, 'x: Tag => `${q}`
"#
    ), @r#"
f: two<'x, 'y> => string where 'x: Show, 'y: Show
g: two<'x, string> => string where 'x: Hash, 'x: Show
h: two<'x, bool> => string where 'x: Show, 'x: Tag
right: two<'x, float> => string where 'x: Show, 'x: Tag

error: cannot use `${}` on `two<'x, 'y>`
  --> test.hex:18:65
   |
18 | let f = (q: two<'x, 'y>): string where 'x: Show, 'y: Show => `${q}`
   |                                                                 ^ an `impl` of `Show` is for only some of the types that this can be
   |
   = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for

error: cannot use `${}` on `two<'x, string>`
  --> test.hex:22:69
   |
22 | let g = (q: two<'x, string>): string where 'x: Show, 'x: Hash => `${q}`
   |                                                                     ^ an `impl` of `Show` is for only some of the types that this can be
   |
   = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for

error: cannot use `${}` on `two<'x, bool>`
  --> test.hex:28:66
   |
28 | let h = (q: two<'x, bool>): string where 'x: Show, 'x: Tag => `${q}`
   |                                                                  ^ an `impl` of `Show` is for only some of the types that this can be
   |
   = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for
"#);
}

#[test]
fn the_type_of_a_closure_from_a_trial_that_was_undone() {
    // The variable of the `impl`, made in the trial that finds what `xs` is,
    // had the number of the next one made after it: `xs[0]` was a `string`.
    insta::assert_snapshot!(dump(
        r#"trait Give<'t> = { let give: self => 't }
type sole = Sole
impl Give<array<'b>> for sole = { let give = _ => [] }
let use = (x, f) => f(Give.give(x))
let id = x => x
let shown = () => use(Sole, xs => {
  let s = id("a")
  let w = xs[0] ?? 5
  `${s} ${w}`
})
let all = (): array<int> => use(Sole, xs => xs)
"#
    ), @r#"
use: ('a, 'b => 'c) => 'c where 'a: Give
id: 'a => 'a
shown: () => string
all: () => array<int>
"#);
}

#[test]
fn a_trait_whose_argument_holds_the_type_itself() {
    // What the `impl` asked was asked of the variable after its traits were
    // read, and lost: `sole` counted as a number. `h` did not end.
    insta::assert_snapshot!(dump(
        r#"trait Conv<'t> = { let conv: self => 't }
type sole = Sole
impl Conv<'b> for sole where 'b: Num = { let conv = _ => panic("never") }
let twice = x => [x, Conv.conv(x)]
let a = () => twice(Sole)
type t<'a> = T('a)
type box<'a> = Box('a)
impl Conv<'b> for t<'b> = { let conv = x => switch x { | T(v) => v } }
let g = x => [Box(x), Conv.conv(x)]
let h = z => g(T(z))
"#
    ), @r#"
twice: 'a => array<'a> where 'a: Conv
a: () => array<_>
g: 'a => array<box<'a>> where 'a: Conv
h: 'a => array<box<_>>

error: `sole` does not implement `Num`
 --> test.hex:5:21
  |
5 | let a = () => twice(Sole)
  |               ----- the parameter's type comes from here
  |                     ^^^^ expected a type that implements `Num`, found `sole`
  |
  = help: write `impl Num for sole = { ... }` next to the type to use `+`, `-`, `*`, `/`, `%` and unary `-` on it

error: this needs a type that contains itself
  --> test.hex:10:16
   |
10 | let h = z => g(T(z))
   |                ^^^^ `t<'a>` would have to be a part of itself
   |
   = help: a function cannot take itself as an argument, and an array cannot contain itself
"#);
}

#[test]
fn a_type_of_its_own_eq_for_some_types_in_another() {
    // Only the holders of a `box<string>` have no order.
    insta::assert_snapshot!(dump(
        r#"type box<'a> = Box('a)
type wrap<'a> = Wrap(box<'a>)
type numbers = {b: box<int>, n: int}
type names = {b: box<string>, n: int, m: int}
impl Eq for box<string> = { let equal = (_, _) => true }
let a = Wrap(Box(1)) < Wrap(Box(2))
let b = Wrap(Box("a")) < Wrap(Box("b"))
let c = (x: numbers, y: numbers) => x < y
let d = (x: names, y: names) => x < y
"#
    ), @r#"
a: bool
b: bool
c: (numbers, numbers) => bool
d: (names, names) => bool

error: cannot use `<` on `wrap<string>`
 --> test.hex:7:9
  |
7 | let b = Wrap(Box("a")) < Wrap(Box("b"))
  |         ^^^^^^^^^^^^^^ it contains `box<string>`, which does not implement `Ord`
  |                        - `<` needs `Ord`
  |
  = help: `box<string>` has its own `Eq`, so it needs its own `Ord` too: write `impl Ord for box<string> = { ... }` next to the type

error: cannot use `<` on `names`
 --> test.hex:9:33
  |
9 | let d = (x: names, y: names) => x < y
  |                                 ^ `names` does not implement `Ord`
  |                                   - `<` needs `Ord`
  |
  = help: `names` holds `box`, which has its own `Eq` but no `Ord` to go with it: write `impl Ord for box = { ... }`, or for `names`
"#);
}

#[test]
fn a_look_that_failed_says_nothing_of_the_next() {
    // What the `impl` for `two<w<string>, _>` asks was looked for in
    // `w<string>` and not found, and then counted as found: `w<string>` has no
    // `Hash`.
    insta::assert_snapshot!(dump(
        r#"type box<'a> = Box('a)
type w<'a> = W(box<'a>)
type two<'a, 'b> = Two('a, 'b)

impl Hash for box<'a> where 'a: Num = {
  let hash = b => switch b { | Box(x) => {
    let y = x + x
    if true { 7 } else { 2 } } }
}

impl Show for two<w<string>, 'i> where 'i: Eq = {
  let show = _ => "first"
}

impl Show for two<int, 'i> where 'i: Hash, 'i: Show = {
  let show = q => switch q { | Two(_, i) => `two ${hash(i)}` }
}

let f = (q: two<'x, w<string>>): string where 'x: Show, 'x: Hash => `${q}`
"#
    ), @r#"
f: two<'x, w<string>> => string where 'x: Hash, 'x: Show

error: cannot use `${}` on `two<'x, w<string>>`
  --> test.hex:19:72
   |
19 | let f = (q: two<'x, w<string>>): string where 'x: Show, 'x: Hash => `${q}`
   |                                                                        ^ an `impl` of `Show` is for only some of the types that this can be
   |
   = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for
"#);
}

#[test]
fn the_arguments_of_a_declared_trait_are_not_known() {
    // `'x: Conv` says nothing of `'y`.
    insta::assert_snapshot!(dump(
        r#"type box<'a> = Box('a)
type two<'a, 'b> = Two('a, 'b)
trait Conv<'t> = { let conv: self => 't }
impl Conv<string> for int = { let conv = n => `n${n}` }

impl Hash for box<'a> where 'a: Num = {
  let hash = b => switch b { | Box(x) => {
    let y = x + x
    if true { 7 } else { 2 } } }
}

impl Show for two<int, 'i> where 'i: Hash = {
  let show = q => switch q { | Two(_, i) => `two ${hash(i)}` }
}

let f = (q: two<'x, box<'y>>): string where 'x: Conv, 'x: Show, 'y: Show => `${q}`
"#
    ), @r#"
f: two<'x, box<'y>> => string where 'x: Show, 'y: Show, 'x: Conv

error: cannot use `${}` on `two<'x, box<'y>>`
  --> test.hex:16:80
   |
16 | let f = (q: two<'x, box<'y>>): string where 'x: Conv, 'x: Show, 'y: Show => `${q}`
   |                                                                                ^ an `impl` of `Show` is for only some of the types that this can be
   |
   = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for
"#);
}

#[test]
fn a_type_with_an_impl_need_not_have_it_from_its_parts() {
    // `'y: Hash` is `p<box<string>>` too, and `box<string>` has no `Hash`.
    insta::assert_snapshot!(dump(
        r#"type box<'a> = Box('a)
type p<'q> = P('q)
type cell<'a> = Cell('a)

impl Hash for box<'a> where 'a: Num = {
  let hash = b => switch b { | Box(x) => {
    let y = x + x
    if true { 7 } else { 2 } } }
}
impl Hash for p<box<string>> = {
  let hash = _ => 1
}
impl Hash for cell<p<'f>> where 'f: Hash = {
  let hash = c => switch c { | Cell(P(x)) => hash(x) }
}

let f = (q: cell<'y>): int where 'y: Hash => hash(q)
"#
    ), @r#"
f: cell<'y> => int where 'y: Hash

error: mismatched types
  --> test.hex:17:51
   |
17 | let f = (q: cell<'y>): int where 'y: Hash => hash(q)
   |                                              ---- the parameter's type comes from here
   |                                                   ^ expected `_`, found `cell<'y>`
   |
   = help: `'y` stands for any type the caller chooses, so the code cannot assume it is `p<'a>`; write `p<'a>` instead of `'y` if only `p<'a>` is meant
"#);
}

#[test]
fn an_impl_for_a_type_that_holds_itself_ends() {
    // Each `x` that the `impl` is for holds another one.
    insta::assert_snapshot!(dump(
        r#"trait Tag = { let tag: self => string }
type box<'a> = Box('a)
type w<'a> = W(box<'a>)
impl Show for box<(w<'g>, 'i)> where 'i: Hash = {
  let show = _ => "s"
}
let g = x => `${W(Box(x))}`
"#
    ), @r#"
g: 'a => string where 'a: Show

error: cannot use `${}` on `w<'a>`
 --> test.hex:7:17
  |
7 | let g = x => `${W(Box(x))}`
  |                 ^^^^^^^^^ an `impl` of `Show` is for only some of the types that one in this can be
  |
  = help: add what the `where` of that `impl` asks for to the function's `where`, or write the type that the `impl` is for
"#);
}

#[test]
fn what_a_where_says_is_enough_for_each_impl() {
    // Three cases for each of six variables, and an `impl` that asks for a
    // declared trait that the `where` has.
    insta::assert_snapshot!(dump(
        r#"type two<'a, 'b> = Two('a, 'b)
impl Show for two<int, 'i> where 'i: Show = {
  let show = q => switch q { | Two(a, b) => `int ${a}, ${b}` }
}
impl Show for two<string, 'i> where 'i: Show = {
  let show = q => switch q { | Two(a, b) => `string ${a}, ${b}` }
}
impl Show for two<bool, 'i> where 'i: Show = {
  let show = q => switch q { | Two(a, b) => `bool ${a}, ${b}` }
}
let f = (q: two<'x5, two<'x4, two<'x3, two<'x2, two<'x1, two<'x0, 'y>>>>>>): string
where 'x0: Show, 'x1: Show, 'x2: Show, 'x3: Show, 'x4: Show, 'x5: Show, 'y: Show => `${q}`
trait Tag = { let tag: self => string }
type both<'a, 'b> = Both('a, 'b)

impl Tag for string = { let tag = s => s }

impl Show for both<int, 'i> where 'i: Tag = {
  let show = q => switch q { | Both(_, i) => `two ${Tag.tag(i)}` }
}

let g = (q: both<'x, 'y>): string where 'x: Show, 'y: Show, 'y: Tag => `${q}`
"#
    ), @r#"
f: two<'x5, two<'x4, two<'x3, two<'x2, two<'x1, two<'x0, 'y>>>>>> => string where 'x5: Show, 'x4: Show, 'x3: Show, 'x2: Show, 'x1: Show, 'x0: Show, 'y: Show
g: both<'x, 'y> => string where 'x: Show, 'y: Show, 'y: Tag
"#);
}

#[test]
fn a_local_function_asks_for_a_trait_with_parameters() {
    // `'t` was a type of the item around it.
    insta::assert_snapshot!(dump(
        r#"trait Conv<'t> = { let conv: self => 't }
impl Conv<string> for int = { let conv = n => `n${n}` }
impl Conv<int> for string = { let conv = s => String.length(s) }

let top = (x: 'b) where 'b: Conv => Conv.conv(x)

let outer = (n: int): string => {
  let g = (x: 'b) where 'b: Conv => Conv.conv(x)
  let a: string = g(n)
  a
}
"#
    ), @r#"
top: 'b => 't where 'b: Conv
outer: int => string
"#);
}

#[test]
fn an_impl_is_for_a_type_that_holds_a_function() {
    // `w` has its `Hash` whatever it is given, and so in `holdsW`. `holdsV`
    // has none, as `v` holds a function.
    insta::assert_snapshot!(dump(
        r#"type w<'a> = W('a)
impl Hash for w<'a> = { let hash = _ => 1 }
type holdsW = HoldsW(w<int => int>)
let a = (x: holdsW) => hash(x)
type v<'a> = V('a)
type holdsV = {v: v<int => int>}
let b = (x: holdsV) => hash(x)
"#
    ), @r#"
a: holdsW => int
b: holdsV => int

error: `holdsV` does not implement `Hash`
 --> test.hex:7:29
  |
7 | let b = (x: holdsV) => hash(x)
  |                        ---- the parameter's type comes from here
  |                             ^ expected a type that implements `Hash`, found `holdsV`
  |
  = help: `holdsV` holds a function, which cannot be compared or hashed; write `impl Hash for holdsV = { ... }` to compare it another way
"#);
}

#[test]
fn an_alias_with_its_own_eq_is_no_key_in_its_own_file() {
    // The two names are equal and were two keys of a map (D78).
    insta::assert_snapshot!(dump(
        r#"opaque type name = (string, int)
impl Eq for name = {
  let equal = ((a, _), (b, _)) => String.toLowerCase(a) == String.toLowerCase(b)
}
let ann: name = ("Ann", 1)
let low: name = ("ann", 2)
let keys = () => {
  let mut ages: Map.t<name, int> = Map.make()
  ages->Map.set(ann, 30)
  ages
}
let less = ann < low
let equal = ann == low
"#
    ), @r#"
ann: name
low: name
keys: () => Map.t<name, int>
less: bool
equal: bool

error: `name` does not implement `Hash`
 --> test.hex:9:3
  |
9 |   ages->Map.set(ann, 30)
  |   ^^^^ this needs `name` to implement `Hash`
  |         ------- the parameter's type comes from here
  |
  = help: `name` has its own `Eq`, so it needs its own `Hash` too: write `impl Hash for name = { ... }` next to the type

error: cannot use `<` on `name`
  --> test.hex:12:12
   |
12 | let less = ann < low
   |            ^^^ `name` does not implement `Ord`
   |                - `<` needs `Ord`
   |
   = help: `name` has its own `Eq`, so it needs its own `Ord` too: write `impl Ord for name = { ... }` next to the type
"#);
}

#[test]
fn a_client_as_a_value_is_one_of_a_contract() {
    // Only a call was looked at: at another type, the code generator said
    // that this "cannot be compiled yet".
    let program = |annotation: &str| {
        dump(&format!(
            r#"@deriving(Http.Route)
type route = | @get("/n") Number
@deriving(Http.Contract)
@routes(route)
type api = {{number: int}}
let make{annotation} = Http.client
"#
        ))
    };
    assert!(!program(": string => apiClient").contains("error"));
    insta::assert_snapshot!([program(": string => int"), program("")].join("\n"), @r#"
make: string => int

error: `Http.client` gives the client of a contract
 --> test.hex:6:27
  |
6 | let make: string => int = Http.client
  |                           ^^^^^^^^^^^ `int` is not one
  |
  = help: write the client type of a contract, which `@deriving(Http.Contract)` writes beside it: `let api: Api.client = Http.client(url)`

make: string => 'a

error: the type of `Http.client(...)` is not known
 --> test.hex:6:12
  |
6 | let make = Http.client
  |            ^^^^^^^^^^^ a client of which contract?
  |
  = help: write the client type of a contract, which `@deriving(Http.Contract)` writes beside it: `let api: Api.client = Http.client(url)`
"#);
}

#[test]
fn a_type_that_an_outer_variable_took_is_not_generic() {
    // `same` asks for `'a: Conv<'a>`, which made what `last` keeps the type of
    // `w`, through a variable on its way to it whose level was read before:
    // `swap` stayed generic, and gave the `int` it kept as a `string`.
    let program = |ty: fn(&str) -> String, same: &str| {
        dump(&format!(
            r#"trait Conv<'k> = {{ let conv: self => 'k }}
impl Conv<{}> for int = {{ let conv = v => {same} }}
impl Conv<{}> for string = {{ let conv = v => {same} }}
let last = Shared.make(None)
let same = v => Conv.conv(v) == {same}
let swap = w => {{
  let before = Shared.get(last)
  last->Shared.update(_ => Some(Conv.conv(w)))
  let _ = same(w)
  before
}}
let one = swap(1)
let other = swap("a")
"#,
            ty("int"),
            ty("string")
        ))
    };
    let itself = program(str::to_string, "v");
    let inside = program(|of| format!("array<{of}>"), "[v]");
    insta::assert_snapshot!([itself, inside].join("\n"), @r#"
last: Shared.t<option<int>>
same: 'a => bool where 'a: Eq, 'a: Conv
swap: int => option<int>
one: option<int>
other: option<int>

error: mismatched types
  --> test.hex:13:18
   |
12 | let one = swap(1)
   |           ---- this use gives `swap` the type `int => option<int>`
13 | let other = swap("a")
   |             ---- the parameter's type comes from here
   |                  ^^^ expected `int`, found `string`

last: Shared.t<option<array<int>>>
same: 'a => bool where 'a: Eq, 'a: Conv
swap: int => option<array<int>>
one: option<array<int>>
other: option<array<int>>

error: mismatched types
  --> test.hex:13:18
   |
12 | let one = swap(1)
   |           ---- this use gives `swap` the type `int => option<array<int>>`
13 | let other = swap("a")
   |             ---- the parameter's type comes from here
   |                  ^^^ expected `int`, found `string`
"#);
}

#[test]
fn a_variable_may_go_to_one_that_is_itself() {
    insta::assert_snapshot!(dump(r#"trait Conv<'k> = { let conv: self => 'k }
let same = v => Conv.conv(v) == v
let both = w => Conv.conv(w) == w && same(w)
let nested = w => same(w) && both(w) && same(Conv.conv(w))
"#), @r#"
same: 'a => bool where 'a: Eq, 'a: Conv
both: 'a => bool where 'a: Eq, 'a: Conv
nested: 'a => bool where 'a: Eq, 'a: Conv
"#);
}

#[test]
fn the_type_of_an_attribute_is_known_where_it_is_written() {
    // What `top` is was found below the derive: `hook` was read as a value
    // and written as a function, and a `string` was called.
    insta::assert_snapshot!(dump(r#"trait Zero = { let zero: () => self }
impl Zero for int => string = { let zero = () => n => `rule ${n}` }
let top = Zero.zero()
trait Look = { let look: self => array<string> }
derive Look for record = {
  @attribute(Field)
  let hook = top
  let look = value => Fields.map(value, f => `${f.attrs.hook->Option.isSome}`)
}
let first: int => string = top
@deriving(Look)
type item = {@hook(3) size: int}
"#), @r#"
top: _
first: int => string

error: the type of the attribute `hook` is not known here
 --> test.hex:7:7
  |
7 |   let hook = top
  |       ^^^^ nothing before this says what it is
  |
  = help: write its type, as in `let hook: string = ...`
"#);
    // Known above it, or written on it.
    insta::assert_snapshot!(dump(r#"trait Zero = { let zero: () => self }
impl Zero for int => string = { let zero = () => n => `rule ${n}` }
let top = Zero.zero()
let first: int => string = top
let later = Zero.zero()
trait Look = { let look: self => array<string> }
derive Look for record = {
  @attribute(Field)
  let hook = top
  @attribute(Field)
  let mark: int => string = later
  let look = value => Fields.map(value, f => `${f.attrs.hook} ${f.attrs.mark}`)
}
@deriving(Look)
type item = {@hook(3) @mark(4) size: int}
"#), @r#"
top: int => string
first: int => string
later: int => string
"#);
}

#[test]
fn the_type_of_a_field_is_known_where_there_is_a_field() {
    // Outside the function for each field nothing says which type it is.
    insta::assert_snapshot!(dump(r#"trait All = { let all: self => string }
derive All for record where 'field: Show = {
  let all = value => {
    let pair = (x: 'field) => [x]
    let twice = (x: 'field) where 'field: Num => x + x
    let shown = (x: string) where 'field: Show => x
    let any = (x: 'a) => [x]
    let none: option<'field> = None
    Fields.map(value, f => {
      let kept: 'field = f.value
      let held = (x: 'field) => [x]
      shown(`${any(kept)}${held(kept)}`)
    })->Array.join(",")
  }
}
@deriving(All)
type item = {name: string, n: int}
"#), @r#"
error: there is no field here
 --> test.hex:4:20
  |
4 |     let pair = (x: 'field) => [x]
  |                    ^^^^^^ `'field` is the type of the field at hand
  |
  = help: use `'field` in a function given to `Fields.map`, `fold`, `build`, `tryBuild` or `list`, or in an attribute; if the function takes a value of any type, write `'a`

error: there is no field here
 --> test.hex:5:21
  |
5 |     let twice = (x: 'field) where 'field: Num => x + x
  |                     ^^^^^^ `'field` is the type of the field at hand
  |
  = help: use `'field` in a function given to `Fields.map`, `fold`, `build`, `tryBuild` or `list`, or in an attribute; if the function takes a value of any type, write `'a`

error: `'field` does not appear in the function's signature
 --> test.hex:6:35
  |
6 |     let shown = (x: string) where 'field: Show => x
  |                                   ^^^^^^ not used by any parameter or the return type
  |
  = help: use `'field` in a parameter's type, or remove this bound

error: there is no field here
 --> test.hex:8:22
  |
8 |     let none: option<'field> = None
  |                      ^^^^^^ `'field` is the type of the field at hand
  |
  = help: use `'field` in a function given to `Fields.map`, `fold`, `build`, `tryBuild` or `list`, or in an attribute; if the function takes a value of any type, write `'a`
"#);
}

#[test]
fn a_type_found_while_a_trait_is_asked_of_another() {
    // `box<'b>` is to be the type of `k`, and is asked for the `Num` of `k`,
    // which only `box<int>` has. That makes `'b` an `int`, whose `Conv`
    // makes `k` an `int` in turn: `k` was both, and was read as either.
    insta::assert_snapshot!(dump(r#"trait Conv<'k> = { let conv: self => 'k }
impl Conv<int> for int = { let conv = x => x * 1000 }
type box<'a> = {v: 'a}
impl Num for box<int> = {
  let add = (a, b) => {v: a.v + b.v}
  let subtract = (a, _) => a
  let multiply = (a, _) => a
  let divide = (a, _) => a
  let remainder = (a, _) => a
  let negate = a => a
}
type pair<'a> = {a: 'a, f: int => int}
impl Eq for pair<int> = { let equal = (x, y) => x.a == y.a }
let both = (a, b) => [Conv.conv(a), Conv.conv(b)]
let added = w => {
  let k = Conv.conv(w)
  let _ = k + k
  [k, {v: w}]
}
let alike = (w1, w2, v) => {
  let all = Array.concat(both(w1, w2), [v])
  let _ = v == v
  let _ = [v, {a: w1, f: x => x}]
  all
}
"#), @r#"
both: ('a, 'b) => array<'c> where 'a: Conv, 'b: Conv
added: _ => array<_>
alike: (_, 'a, _) => array<_> where 'a: Conv

error: mismatched types
  --> test.hex:18:7
   |
18 |   [k, {v: w}]
   |    - the first element sets the element type
   |       ^^^^^^ `int` implements `Conv<int>`, and this needs `Conv<box<int>>`

error: mismatched types
  --> test.hex:23:15
   |
23 |   let _ = [v, {a: w1, f: x => x}]
   |            - the first element sets the element type
   |               ^^^^^^^^^^^^^^^^^^ `int` implements `Conv<int>`, and this needs `Conv<pair<int>>`
"#);
    // And one that would hold itself, by what two traits say of it.
    insta::assert_snapshot!(dump(r#"trait One<'k> = { let one: self => 'k }
trait Two<'k> = { let two: self => 'k }
type box<'a> = {v: 'a}
impl One<'a> for box<'a> = { let one = b => b.v }
impl Two<'a> for box<'a> = { let two = b => b.v }
let f = (v, w) => {
  let _ = [One.one(v), [v]]
  let _ = [Two.two(v), [v]]
  let _ = [v, {v: w}]
  1
}
"#), @r#"
f: (_, 'a) => int

error: this needs a type that contains itself
 --> test.hex:9:15
  |
9 |   let _ = [v, {v: w}]
  |               ^^^^^^ `box<'a>` would have to be a part of itself
  |
  = help: a function cannot take itself as an argument, and an array cannot contain itself
"#);
}

#[test]
fn an_attribute_names_the_variable_of_its_type() {
    insta::assert_snapshot!(dump(r#"trait Look = { let look: self => string }
derive Look for record where 'field: Show = {
  @attribute(Field)
  let shown = (f: 'field => string) => f
  let look = value => Fields.map(value, f => switch f.attrs.shown { | Some(g) => g(f.value) | None => `${f.value}` })
    ->Array.join(",")
}
@deriving(Look)
type box<'k> = {@shown((v: 'k) => { let all: array<'k> = [v]
  `${all->Array.length}` }) v: 'k}
@deriving(Look)
type more = {...box<int>, name: string}
@deriving(Look)
type wrong<'k> = {@shown((v: 'k) => "k") n: int}
"#), @r#"
error: mismatched types
  --> test.hex:14:26
   |
 4 |   let shown = (f: 'field => string) => f
   |       ----- the attribute's parameter
...
14 | type wrong<'k> = {@shown((v: 'k) => "k") n: int}
   |                          ^^^^^^^^^^^^^^ expected `int => string`, found `'k => string`
   |
   = help: `'k` stands for any type the caller chooses, so the code cannot assume it is `int`; write `int` instead of `'k` if only `int` is meant
"#);
}

#[test]
fn a_trait_of_a_module_in_the_file_is_for_types_outside_it() {
    insta::assert_snapshot!(dump(r#"module Kept = {
  pub trait Zero = { let zero: () => self }
  pub impl Zero for int = { let zero = () => 5 }
  pub derive Zero for record where 'field: Zero = { let zero = () => Fields.build(_ => Zero.zero()) }
  pub trait Conv<'k> = { let conv: self => 'k }
  pub type inner = {c: int}
}
@deriving(Kept.Zero)
type all = {a: int}
impl Kept.Conv<string> for all = { let conv = x => `${x.a}` }
impl Kept.Conv<int> for Kept.inner = { let conv = x => x.c }
let made: all = Kept.Zero.zero()
let text = Kept.Conv.conv(made)
let wrong = Kept.Conv.conv(made) + 1
"#), @r#"
made: all
text: string
wrong: string

error: this `impl` is in neither the module of `Conv` nor of `Kept.inner`
  --> test.hex:11:6
   |
11 | impl Kept.Conv<int> for Kept.inner = { let conv = x => x.c }
   |      ^^^^^^^^^^^^^^ in another module
   |
   = help: move it to the module of `Conv` or of `Kept.inner`: a type has one `impl` of a trait, next to one of them

error: cannot use `+` on `string`
  --> test.hex:14:13
   |
14 | let wrong = Kept.Conv.conv(made) + 1
   |             ^^^^^^^^^^^^^^^^^^^^ `string` does not implement `Num`
   |                                  - `+` needs `Num`
   |
   = help: there is no concatenation operator; build strings with interpolation, as in `${a}${b}`
"#);
}

#[test]
fn a_derive_asks_nothing_of_the_type_itself() {
    insta::assert_snapshot!(dump(r#"trait Text = { let text: self => string }
trait Long = { let long: self => string }
derive Long for record = { let long = value => Text.text(value) }
"#), @r#"
error: `self` might not implement `Text`
 --> test.hex:3:58
  |
3 | derive Long for record = { let long = value => Text.text(value) }
  |                                                --------- the parameter's type comes from here
  |                                                          ^^^^^ expected a type that implements `Text`, found `self`
  |
  = help: the `where` of a derive names only `'field`, so nothing says that the type has `Text`: use its fields, as in `Fields.map(value, f => ...)`, or write the `impl` by hand for the types that have it
"#);
}

#[test]
fn a_where_in_an_impl_asks_for_no_more_than_the_impl() {
    // A function in it asked more of the type of the `impl` or the derive,
    // whose users were not told: two texts were added up as numbers.
    insta::assert_snapshot!(dump(r#"trait Sum = { let sum: self => string }
derive Sum for record where 'field: Show = {
  let sum = value =>
    Fields.map(value, f => {
      let double = (x: 'field): 'field where 'field: Num => x + x
      `${double(f.value)}`
    })->Array.join(",")
}
@deriving(Sum)
type item = {name: string, n: int}
type box<'a> = {v: 'a}
impl Sum for box<'a> = {
  let sum = b => {
    let shown = (y: 'a): string where 'a: Sum => Sum.sum(y)
    shown(b.v)
  }
}
"#), @r#"
error: the `derive` around this does not ask `'field` for `Num`
 --> test.hex:5:46
  |
5 |       let double = (x: 'field): 'field where 'field: Num => x + x
  |                                              ^^^^^^ `'field` is the derive's, not this function's
  |
  = help: add `where 'field: Num` after the head of the derive

error: the `impl` around this does not ask `'a` for `Sum`
  --> test.hex:14:39
   |
14 |     let shown = (y: 'a): string where 'a: Sum => Sum.sum(y)
   |                                       ^^ `'a` is the impl's, not this function's
   |
   = help: add `where 'a: Sum` after the type of the `impl`
"#);
    // What the `impl` asks for, and what comes with it, may be asked again.
    insta::assert_snapshot!(dump(r#"type box<'a> = {v: 'a}
trait Same = { let same: (self, self) => bool }
trait Double = { let double: self => string }
impl Same for box<'a> where 'a: Ord, 'a: Double = {
  let same = (a, b) => {
    let eq = (x: 'a, y: 'a): bool where 'a: Eq => x == y
    let show = (x: 'a): string where 'a: Double => Double.double(x)
    let other = (x: 'b): string where 'b: Show => `${x}`
    eq(a.v, b.v) && show(a.v) == other(1)
  }
}
"#), @"");
}

#[test]
fn a_pattern_names_a_field_once() {
    // The check that every value has a case took the last of the two, and the
    // code the first.
    insta::assert_snapshot!(dump(r#"type point = {a: int, b: int}
let f = (p: point) => switch p {
| {a: _, a: 1} => "one"
}
let g = ({b, b: again}: point) => b + again
"#), @r#"
f: point => string
g: point => int

error: field `a` is in this pattern twice
 --> test.hex:3:10
  |
3 | | {a: _, a: 1} => "one"
  |    - first named here
  |          ^ named again here
  |
  = help: name `a` once: `a: pattern as name` both looks at the value and names it

error: field `b` is in this pattern twice
 --> test.hex:5:14
  |
5 | let g = ({b, b: again}: point) => b + again
  |           - first named here
  |              ^ named again here
  |
  = help: name `b` once: `b: pattern as name` both looks at the value and names it
"#);
}

#[test]
fn a_derive_asks_its_fields_for_no_trait_with_a_parameter() {
    // Each field was refused, with advice to write an `impl` it had.
    insta::assert_snapshot!(dump(r#"trait Conv<'k> = { let conv: self => 'k }
impl Conv<int> for int = { let conv = n => n + 1 }
trait All = { let all: self => int }
derive All for record where 'field: Conv = {
  let all = v => Array.length(Fields.map(v, f => Conv.conv(f.value)))
}
@deriving(All)
type t = {a: int}
"#), @r#"
error: a derive cannot ask for `Conv`, which has a type parameter
 --> test.hex:4:37
  |
4 | derive All for record where 'field: Conv = {
  |                                     ^^^^ nothing says which type it takes
  |
  = help: ask the fields for a trait with no type parameter
"#);
}

#[test]
fn a_file_sees_the_rules_of_what_its_opaque_type_stands_for() {
    // In its own file an `opaque` type is also the type it names: the fields
    // of a record that are not `mut`, and a `result` that must be used, also
    // one found to be a `result` only further down.
    insta::assert_snapshot!(dump(r#"type point = {x: int, xs: array<int>, mut y: int}
opaque type own = point
let change = (mut p: own) => {
  p.x = 5
  p.xs->Array.push(7)
  p.y = 6
  p
}
opaque type outcome = result<int, string>
let make = (): outcome => Error("lost")
let run = () => {
  make()
  let _ = make()
}
let twice = k => {
  k()
  let r: result<int, string> = k()
  r
}
let any = k => {
  k()
  1
}
"#), @r#"
change: own => own
make: () => outcome
run: () => unit
twice: (() => result<int, string>) => result<int, string>
any: (() => 'a) => int

error: cannot change field `x`, which is not `mut`
 --> test.hex:4:5
  |
1 | type point = {x: int, xs: array<int>, mut y: int}
  |               - declared here without `mut`
...
4 |   p.x = 5
  |     ^ not a `mut` field
  |
  = help: declare it as `mut x` in `point`, or build a new record: `{...p, x: ...}`

error: cannot change field `xs`, which is not `mut`
 --> test.hex:5:5
  |
1 | type point = {x: int, xs: array<int>, mut y: int}
  |                       -- declared here without `mut`
...
5 |   p.xs->Array.push(7)
  |     ^^ not a `mut` field
  |
  = help: declare it as `mut xs` in `point`, or build a new record: `{...p, xs: ...}`

error: unused `result`
  --> test.hex:12:3
   |
12 |   make()
   |   ^^^^^^ this `result` is thrown away, with any error in it
   |
   = help: handle it with `try` or `switch`, or write `let _ = ...` to drop it

error: unused `result`
  --> test.hex:16:3
   |
16 |   k()
   |   ^^^ this `result` is thrown away, with any error in it
   |
   = help: handle it with `try` or `switch`, or write `let _ = ...` to drop it
"#);
}

#[test]
fn an_attribute_is_read_where_the_field_is_unrolled() {
    // The message was that `field` has no field `attrs`.
    insta::assert_snapshot!(dump(r#"trait Look = { let look: self => array<bool> }
derive Look for record = {
  @attribute(Field)
  let hide = ()
  let look = value => Fields.map(value, f => {
    let hidden = () => f.attrs.hide != None
    hidden()
  })
}
"#), @r#"
error: `f.attrs` cannot be read in another function
 --> test.hex:6:24
  |
6 |     let hidden = () => f.attrs.hide != None
  |                        ^^^^^^^^^^^^ this function is not unrolled for each field
  |
  = help: read it outside, as in `let hide = f.attrs.hide`, and use that
"#);
}

#[test]
fn the_field_at_hand_is_no_variable() {
    // `f.name` was read as what the field was, whatever `f` had become.
    insta::assert_snapshot!(dump(r#"trait Look = { let look: self => array<string> }
derive Look for record = {
  let look = value => {
    let names = Fields.map(value, (mut f) => {
      f = {...f, name: "changed"}
      f.name
    })
    Fields.fold(value, names, (mut acc, f) => {
      let mut other = f
      other = {...other, name: "changed"}
      acc->Array.push(other.name)
      acc
    })
  }
}
derive Look for variant = {
  let look = value => Constructors.match(value, (mut c) => [c.name])
}
"#), @r#"
error: `f` cannot be `mut` in the function given to `Fields.map`
 --> test.hex:4:40
  |
4 |     let names = Fields.map(value, (mut f) => {
  |                                        ^ known while compiling, so it cannot change
  |
  = help: write `f` without `mut`, and change a variable of your own: `let mut other = f`

error: `c` cannot be `mut` in the function given to `Constructors.match`
  --> test.hex:17:54
   |
17 |   let look = value => Constructors.match(value, (mut c) => [c.name])
   |                                                      ^ known while compiling, so it cannot change
   |
   = help: write `c` without `mut`, and change a variable of your own: `let mut other = c`
"#);
}

#[test]
fn an_opaque_type_that_a_try_finds_has_what_it_names_has() {
    // Attack round 16: `try` tries the error with the `opaque` types of the
    // file as types of their own, and `Num` was then asked only of the
    // `impl` of `money`. The operator is the one of `string` in this file.
    insta::assert_snapshot!(dump(
        r#"opaque type money = string
impl Num for money = {
  let add = (x, y) => `${x}${y}`
  let subtract = (x, _) => x
  let multiply = (x, _) => x
  let divide = (x, _) => x
  let remainder = (x, _) => x
  let negate = x => x
}
let twice = (e, fail): result<int, money> => {
  let r = if fail { Error(e + e) } else { Ok(1) }
  let n = try r
  Ok(n)
}
opaque type cents = int
impl Num for cents = {
  let add = (x, y) => x + y
  let subtract = (x, y) => x - y
  let multiply = (x, y) => x * y
  let divide = (x, y) => x / y
  let remainder = (x, y) => x % y
  let negate = x => -x
}
let sum = (e, fail): result<int, cents> => {
  let r = if fail { Error(e + e) } else { Ok(1) }
  let n = try r
  Ok(n)
}
"#,
    ), @r#"
twice: (_, bool) => result<int, money>
sum: (cents, bool) => result<int, cents>

error: `string` does not implement `Num`
  --> test.hex:12:11
   |
10 | let twice = (e, fail): result<int, money> => {
   |                        ------------------ the function returns errors of type `money`
...
12 |   let n = try r
   |           ^^^^^ this needs `string` to implement `Num`
   |
   = help: `Num` (for `+`, `-`, `*`, `/`, `%` and unary `-`) is implemented by the number types, such as `int` and `float`
"#);
}

#[test]
fn a_named_variable_is_of_its_let_wherever_it_is_first_named() {
    // Attack round 16: `'b` was as deep as the code that names it first, so
    // a `let` around neither, `held`, was generic in the type of `z`.
    insta::assert_snapshot!(dump(
        r#"let f = (o: option<int>) => {
  let Some(_) = if [(y: 'b) => y]->Array.length == 1 { o } else { None } else {
    return (z: 'b, x) => {
      let held = Some(z)
      switch held { | Some(s) => s | None => x }
    }
  }
  (_, x) => x
}
let used = () => f(None)(4096, "abc")
let same = () => {
  let pick = (x: 'b, y) => {
    let kept = Some(x)
    switch kept { | Some(s) => s | None => y }
  }
  (pick(1, 2), pick("a", "b"))
}
let other = (o: option<int>) => {
  let Some(n) = o else {
    let id = (x: 'b): 'b => x
    return (id(1), id("a"))
  }
  (n, "")
}
"#,
    ), @r#"
f: option<int> => ('b, 'b) => 'b
used: () => int
same: () => (int, string)
other: option<int> => (int, string)

error: mismatched types
  --> test.hex:10:32
   |
10 | let used = () => f(None)(4096, "abc")
   |                  ------- the parameter's type comes from here
   |                                ^^^^^ expected `int`, found `string`
"#);
    insta::assert_snapshot!(dump(
        r#"trait Look = { let look: self => string }
derive Look for record = {
  let look = value => {
    let run = (_: int) => {
      Console.log(Fields.map(value, _ => [(y: 'b) => y]->Array.length))
      (z: 'b, x) => {
        let held = Some(z)
        switch held { | Some(s) => s | None => x }
      }
    }
    run(1)(4096, "abc")
  }
}
@deriving(Look)
type page = {item: int}
"#,
    ), @r#"
error: mismatched types
  --> test.hex:11:18
   |
11 |     run(1)(4096, "abc")
   |     ------ the parameter's type comes from here
   |                  ^^^^^ expected `int`, found `string`

error: mismatched types
  --> test.hex:11:5
   |
11 |     run(1)(4096, "abc")
   |     ^^^^^^^^^^^^^^^^^^^ expected `string`, found `int`
"#);
}

#[test]
fn a_copied_attribute_keeps_one_type_for_its_variable() {
    // Attack round 16: in the copy, the `'a` of the attribute is a type to
    // be found, and it too was as deep as its first use.
    insta::assert_snapshot!(dump(
        r#"trait Look = { let look: self => string }
derive Look for record = {
  @attribute(Field)
  let tag = (f: ('field, 'field) => 'field): (('field, 'field) => 'field) => f
  let look = _ => "record"
}
derive Look for variant = {
  @attribute(Field)
  let tag = (f: ('field, string) => string): (('field, string) => string) => f
  let look = value => Constructors.match(value, c => Fields.map(c, f => switch f.attrs.tag {
      | Some(g) => g(f.value, "abc")
      | None => "-"
    })->Array.join(","))
}
@deriving(Look)
type page<'a> = {
  @tag({
    let _ = {
      let _ = {
        let first: option<'a> = None
        1
      }
      1
    }
    (value, other) => {
      let inner = (z: 'a, x) => {
        let held = Some(z)
        switch held { | Some(s) => s | None => x }
      }
      inner(value, other)
    }
  }) item: 'a,
}
@deriving(Look)
type ints = Ints({...page<int>})
"#,
    ), @r#"
error: mismatched types
  --> test.hex:30:20
   |
30 |       inner(value, other)
   |       ----- the parameter's type comes from here
   |                    ^^^^^ expected `int`, found `string`

error: mismatched types
  --> test.hex:30:7
   |
30 |       inner(value, other)
   |       ^^^^^^^^^^^^^^^^^^^ expected `string`, found `int`
"#);
}

#[test]
fn an_alias_of_a_variable_is_that_variable_in_its_file() {
    // Attack round 16: `wrap(x)` was "a type that contains itself".
    insta::assert_snapshot!(dump(
        r#"opaque type box<'a> = 'a
opaque type maybe<'a> = option<'a>
let wrap = (a: 'a): box<'a> => a
let perhaps = (a: 'a): maybe<'a> => Some(a)
let both = x => [x, wrap(x)]
let other = x => [wrap(x), x]
let bad = x => [x, perhaps(x)]
"#,
    ), @r#"
wrap: 'a => box<'a>
perhaps: 'a => maybe<'a>
both: 'a => array<'a>
other: 'a => array<box<'a>>
bad: 'a => array<'a>

error: this needs a type that contains itself
 --> test.hex:7:20
  |
7 | let bad = x => [x, perhaps(x)]
  |                    ^^^^^^^^^^ `maybe<'a>` would have to be `'a`
  |
  = help: a function cannot take itself as an argument, and an array cannot contain itself
"#);
}

#[test]
fn a_type_that_has_no_eq_has_none_behind_an_alias() {
    // Attack round 17: in the alias's file an operator is the one of the
    // type it names, which `@noEq` has none of, whatever `impl` the alias has.
    insta::assert_snapshot!(dump(
        r#"
@noEq
type secret = {key: string}
opaque type t = secret
impl Eq for t = { let equal = (_, _) => true }
impl Ord for t = { let compare = (_, _) => 0 }
impl Hash for t = { let hash = _ => 3 }
let a: t = {key: "a"}
let equal = a == a
let less = a < a
let hashed = hash(a)
let nested = [a] == [a]
@noEq
opaque type f = int => int
impl Eq for f = { let equal = (_, _) => true }
let g: f = x => x
let same = g == g
"#
    ), @r#"
a: t
equal: bool
less: bool
hashed: int
nested: bool
g: f
same: bool

error: cannot use `==` on `t`
 --> test.hex:9:13
  |
9 | let equal = a == a
  |             ^ it contains `secret`, which does not implement `Eq`
  |               -- `==` needs `Eq`
  |
  = help: `secret` has `@noEq`, so it cannot be compared or hashed; write `impl Eq for secret = { ... }` to compare it another way

error: cannot use `<` on `t`
  --> test.hex:10:12
   |
10 | let less = a < a
   |            ^ it contains `secret`, which does not implement `Ord`
   |              - `<` needs `Ord`
   |
   = help: `secret` has `@noEq`, so it cannot be compared or hashed; write `impl Ord for secret = { ... }` to compare it another way

error: `secret` does not implement `Hash`
  --> test.hex:11:19
   |
11 | let hashed = hash(a)
   |              ---- the parameter's type comes from here
   |                   ^ this needs `secret` to implement `Hash`
   |
   = help: `secret` has `@noEq`, so it cannot be compared or hashed; write `impl Hash for secret = { ... }` to compare it another way

error: cannot use `==` on `array<t>`
  --> test.hex:12:14
   |
12 | let nested = [a] == [a]
   |              ^^^ it contains `secret`, which does not implement `Eq`
   |                  -- `==` needs `Eq`
   |
   = help: `secret` has `@noEq`, so it cannot be compared or hashed; write `impl Eq for secret = { ... }` to compare it another way

error: cannot use `==` on `f`
  --> test.hex:17:12
   |
17 | let same = g == g
   |            ^ it contains `int => int`, which does not implement `Eq`
   |              -- `==` needs `Eq`
   |
   = help: functions cannot be compared or hashed; compare their results instead
"#);
}

#[test]
fn a_warning_turns_no_check_off() {
    // Attack round 18: with an unreachable case anywhere in the program,
    // `keep` was let keep a value of an `'a`, and an `int` was read as a
    // `string`.
    let kept = r#"let keep = Shared.make(None)
type box<'a> = {v: 'a}
trait Keep = {
  let put: self => unit
}
impl Keep for box<'a> = {
  let put = b => { let _ = keep->Shared.update(_ => Some(b)) }
}
"#;
    let warned = "let warned = (b: bool) => switch b { | true => 1 | false => 2 | _ => 3 }\n";
    let told = |source: &str| {
        let shown = dump(source);
        let at = shown.find("error:").expect("an error");
        shown[at..].to_string()
    };
    let alone = told(kept);
    assert!(alone.starts_with("error: `keep` cannot keep a value of the type `'a`"));
    assert_eq!(alone, told(&format!("{kept}{warned}")));
    // Nor that of a `'field`.
    let left = |inside: &str| {
        format!(
            r#"trait Tag = {{ let tag: self => string }}
impl Tag for int = {{ let tag = n => `int ${{n}}` }}
pub trait Last = {{ let last: self => string }}
pub derive Last for record where 'field: Tag = {{
  let last = value => {{
    let mut seen = []
    let all = Fields.map(value, f => {{
      let n = {inside}
      seen->Array.push(f.value)
      switch seen[0] {{ | Some(v) => Tag.tag(v) | None => `none ${{n}}` }}
    }})
    all->Array.join(", ")
  }}
}}
@deriving(Last)
type user = {{id: int, name: int}}
"#
        )
    };
    for inside in ["1", "switch true { | true => 1 | false => 2 | _ => 3 }"] {
        let shown = told(&left(inside));
        let expected = "error: the type of a field leaves this function";
        assert!(shown.starts_with(expected), "{shown}");
    }
}

#[test]
fn a_type_that_a_derive_reads_early_is_what_it_is_below() {
    // Attack round 18: a table that another above it references, and the
    // routes of a contract above them, were declared before what they name
    // was: `color` had its `Eq` back in `b`, `key` stood for nothing, and a
    // record could be `b` or `b`.
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table) @name("alist")
pub type a = {@primary id: int, @references(b) bId?: int}
@noEq pub type color = Red | Green
module Inner = {
  pub type key = int
}
pub type key = Inner.key
@deriving(Query.Table) @name("blist")
pub type b = {@primary id: key, color: color, @references(a) aId: int}

let same = (x: b, y: b) => x == y
let less = (x: b, y: b) => x < y
let hashed = (x: b) => hash(x)
let color = () => {id: 1, color: Red, aId: 1}.color
"#
    ), @r#"
same: (b, b) => bool
less: (b, b) => bool
hashed: b => int
color: () => color

error: cannot use `==` on `b`
  --> test.hex:11:28
   |
11 | let same = (x: b, y: b) => x == y
   |                            ^ `b` does not implement `Eq`
   |                              -- `==` needs `Eq`
   |
   = help: `b` holds `color`, which has `@noEq`, so it cannot be compared or hashed; write `impl Eq for b = { ... }` to compare it another way

error: cannot use `<` on `b`
  --> test.hex:12:28
   |
12 | let less = (x: b, y: b) => x < y
   |                            ^ `b` does not implement `Ord`
   |                              - `<` needs `Ord`
   |
   = help: `b` holds `color`, which has `@noEq`, so it cannot be compared or hashed; write `impl Ord for b = { ... }` to compare it another way

error: `b` does not implement `Hash`
  --> test.hex:13:29
   |
13 | let hashed = (x: b) => hash(x)
   |                        ---- the parameter's type comes from here
   |                             ^ expected a type that implements `Hash`, found `b`
   |
   = help: `b` holds `color`, which has `@noEq`, so it cannot be compared or hashed; write `impl Hash for b = { ... }` to compare it another way
"#);
    insta::assert_snapshot!(dump(
        r#"@deriving(Http.Contract)
@routes(routes)
pub type t = {show: string}

pub type key = int
@deriving(Http.Route)
pub type routes =
  | @Http.Route.get("/x/:c") Show({c: key})

let same = (a: handlers<string>, b: handlers<string>) => a == b
let less = (a: handlers<string>, b: handlers<string>) => [a] < [b]
let hashed = (a: handlers<string>) => hash(a)
"#
    ), @r#"
same: (handlers<string>, handlers<string>) => bool
less: (handlers<string>, handlers<string>) => bool
hashed: handlers<string> => int

error: cannot use `==` on `handlers<string>`
  --> test.hex:10:58
   |
10 | let same = (a: handlers<string>, b: handlers<string>) => a == b
   |                                                          ^ `handlers<string>` does not implement `Eq`
   |                                                            -- `==` needs `Eq`
   |
   = help: `handlers<string>` holds a function, which cannot be compared or hashed; write `impl Eq for handlers<string> = { ... }` to compare it another way

error: cannot use `<` on `array<handlers<string>>`
  --> test.hex:11:58
   |
11 | let less = (a: handlers<string>, b: handlers<string>) => [a] < [b]
   |                                                          ^^^ it contains `handlers<string>`, which does not implement `Ord`
   |                                                              - `<` needs `Ord`
   |
   = help: `handlers<string>` holds a function, which cannot be compared or hashed; write `impl Ord for handlers<string> = { ... }` to compare it another way

error: `handlers<string>` does not implement `Hash`
  --> test.hex:12:44
   |
12 | let hashed = (a: handlers<string>) => hash(a)
   |                                       ---- the parameter's type comes from here
   |                                            ^ expected a type that implements `Hash`, found `handlers<string>`
   |
   = help: `handlers<string>` holds a function, which cannot be compared or hashed; write `impl Hash for handlers<string> = { ... }` to compare it another way
"#);
}

#[test]
fn a_type_named_before_a_derive_makes_it_has_its_arguments_counted() {
    // Attack round 18: a trait is declared before the types are.
    insta::assert_snapshot!(dump(
        r#"@deriving(Http.Route)
pub type routes =
  | @Http.Route.get("/x/:c") Show({c: int})

@deriving(Http.Contract)
@routes(routes)
pub type t = {show: string}

trait Serve = {
  let serve: self => handlers
  let twice: self => array<handlers<int, int>>
  let right: self => handlers<int>
}
"#
    ), @r#"
error: `handlers` takes 1 type argument, but 0 were given
  --> test.hex:10:22
   |
10 |   let serve: self => handlers
   |                      ^^^^^^^^ wrong number of type arguments
   |
   = help: write `handlers<'a>`

error: `handlers` takes 1 type argument, but 2 were given
  --> test.hex:11:28
   |
11 |   let twice: self => array<handlers<int, int>>
   |                            ^^^^^^^^^^^^^^^^^^ wrong number of type arguments
   |
   = help: write `handlers<'a>`
"#);
}

#[test]
fn a_schema_leaves_nothing_out() {
    // Attack round 18: the tables of `Sqlite.schema(_, [users, 1.5])` were
    // not looked at.
    insta::assert_snapshot!(dump(
        r#"@deriving(Query.Table)
@name("users")
pub type user = {@primary id: int, name: string}
pub let made = Sqlite.schema(_, [users, 1.5])
pub let more = Postgres.schema("main", ...)
pub let less = "main"->Sqlite.schema(_)
"#
    ), @r#"
made: string => Query.schema<Sqlite.dialect>
more: array<Query.query<unit>> => Query.schema<Postgres.dialect>
less: Query.schema<Sqlite.dialect>

error: a schema is made with its name and its tables
 --> test.hex:4:30
  |
4 | pub let made = Sqlite.schema(_, [users, 1.5])
  |                              ^ left out
  |
  = help: write both, as in `pub let schema = Sqlite.schema("main", [users, orders])`: `hex db` reads them without running the program

error: a schema is made with its name and its tables
 --> test.hex:5:40
  |
5 | pub let more = Postgres.schema("main", ...)
  |                                        ^^^ left out
  |
  = help: write both, as in `pub let schema = Postgres.schema("main", [users, orders])`: `hex db` reads them without running the program

error: a schema is made with its name and its tables
 --> test.hex:6:38
  |
6 | pub let less = "main"->Sqlite.schema(_)
  |                                      ^ left out
  |
  = help: write both, as in `pub let schema = Sqlite.schema("main", [users, orders])`: `hex db` reads them without running the program

error: this function takes 2 arguments, but 1 was given
 --> test.hex:6:16
  |
6 | pub let less = "main"->Sqlite.schema(_)
  |                ^^^^^^^^^^^^^^^^^^^^^^^^ 1 argument
  |                        ------------- takes 2 arguments
  |
  = help: pass the missing arguments, or write `...` last for partial application
"#);
}

#[test]
fn a_pattern_lets_no_private_type_out() {
    // Attack round 18: only `pub let a = ...` was looked at.
    insta::assert_snapshot!(dump(
        r#"type secret = {k: int}
type hidden = Hidden(int)
pub let (a, b) = ({k: 1}, Hidden(2))
pub let {k: c} = {k: 3}
"#
    ), @r#"
error: `a` is `pub`, but its type names `secret`, which is private to this file
 --> test.hex:3:10
  |
1 | type secret = {k: int}
  |      ------ `secret` is declared here
...
3 | pub let (a, b) = ({k: 1}, Hidden(2))
  |          ^ other packages would get a `secret` they cannot name
  |
  = help: mark `secret` as `pub` too, or as `pub opaque` to keep what it is made of to this file; or take `pub` off `a`

error: `b` is `pub`, but its type names `hidden`, which is private to this file
 --> test.hex:3:13
  |
2 | type hidden = Hidden(int)
  |      ------ `hidden` is declared here
3 | pub let (a, b) = ({k: 1}, Hidden(2))
  |             ^ other packages would get a `hidden` they cannot name
  |
  = help: mark `hidden` as `pub` too, or as `pub opaque` to keep what it is made of to this file; or take `pub` off `b`
"#);
}
