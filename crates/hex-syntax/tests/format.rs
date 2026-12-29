//! `hex fmt` (T53, D18): the examples are already in their layout, the
//! formatter changes nothing the second time, and messy input comes out in
//! one layout.

use std::path::{Path, PathBuf};

use hex_syntax::format::{format, FormatError};
use hex_syntax::{parse, SourceFile};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fmt(text: &str) -> String {
    match format(&SourceFile::new("test.hex", text)) {
        Ok(out) => out,
        Err(e) => panic!("not formatted: {e:?}"),
    }
}

/// The `.hex` files in `dir`, relative to the repository.
fn hex_files(dir: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(root().join(dir))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "hex"))
        .collect();
    files.sort();
    files
}

#[test]
fn the_m1_examples_do_not_change() {
    let files = hex_files("examples/m1");
    assert_eq!(files.len(), 5, "{files:?}");
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(fmt(&text), text, "{}", path.display());
    }
}

/// Formats `text` twice and checks that the second time changes nothing.
fn idempotent(name: &str, text: &str) {
    let once = match format(&SourceFile::new(name, text)) {
        Ok(out) => out,
        Err(e) => panic!("{name} not formatted: {e:?}"),
    };
    let twice = fmt(&once);
    assert_eq!(twice, once, "{name} changed the second time");
    for (i, line) in once.lines().enumerate() {
        // Comments at the end of a line do not count (D18).
        let code = line.split("//").next().unwrap_or(line);
        let long_text = line.contains('"') || line.contains('`');
        assert!(
            code.trim_end().chars().count() <= 80 || long_text,
            "{name}:{}: longer than 80 columns:\n{line}",
            i + 1
        );
    }
}

#[test]
fn formatting_twice_changes_nothing() {
    let mut count = 0;
    for dir in [
        "examples/m1",
        "examples/todo-api/src",
        "lib/core",
        "lib/hex",
    ] {
        for path in hex_files(dir) {
            let text = std::fs::read_to_string(&path).unwrap();
            // The templates of the number modules, with `#marker` lines and
            // `{t}` placeholders, are Hex only once the compiler fills them.
            if dir == "lib/core" && text.lines().any(|line| line.starts_with('#')) {
                continue;
            }
            idempotent(&path.display().to_string(), &text);
            count += 1;
        }
    }
    // Every `rescript` block of the spec that parses as a file of its own.
    for name in ["overview.md", "reference.md", "stdlib.md"] {
        let spec = std::fs::read_to_string(root().join("docs/spec").join(name)).unwrap();
        for (i, block) in spec.split("```rescript\n").skip(1).enumerate() {
            let code = block.split("```").next().unwrap_or("");
            let file = SourceFile::new("block.hex", code);
            if !parse(&file).diagnostics.is_empty() {
                continue;
            }
            idempotent(&format!("{name} block {}", i + 1), code);
            count += 1;
        }
    }
    assert!(count >= 30, "only {count} files");
}

#[test]
fn messy_input() {
    insta::assert_snapshot!(fmt(r#"
type shape=|Circle({radius:float})|Rect({w:float,h:float,})
type  point = { x : float , mut y:float }
let   area=(s:shape):float=>switch s {|Circle({radius})=>Float.pi*radius*radius
|Rect({w,h})=>w*h}
let add = (a,b) => {
    return a+b
}
let pick = (flag: bool, a: string, b: string) => if flag {a} else {b}



let main=(_args:array<string>):result<unit,Error.t> =>{
  let mut total=0
  for x in [1,2,3] {total=total+x}
  [10,20]->Array.forEach((x)=>{ total = total+x })
  let names = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta"]
  let long = someFunction(firstArgument, secondArgument, thirdArgument, fourthOne)
  let chained = names->Array.map(n => n)->Array.filter(n => n != "beta")->Array.sortBy(compare)
  let ok = total > 3 && total < 100 || total == 1000 && names->Array.length > 2 && true
  if (total > 3) { Console.log(`total ${total + 1}`) } else if total < 0 {
    Console.log("negative") } else { Console.log("small") }
  let p = {x: 1.0, y: (2.0)}
  let q = (a + b) * c - (d - e) - -f
  Ok()
}
"#));
}

#[test]
fn routes_keep_a_line_each() {
    // T172: a constructor with attributes is on a line of its own, and a
    // comment above one stays there.
    let messy = "@deriving(Http.Route)\ntype t = @Http.Route.get(\"/\") Home\n\
                 // the users\n| @Http.Route.get(\"/users/:id\")   User({id: int}) | Plain\n";
    let once = fmt(messy);
    assert_eq!(
        once,
        "@deriving(Http.Route)\ntype t =\n  | @Http.Route.get(\"/\") Home\n  \
         // the users\n  | @Http.Route.get(\"/users/:id\") User({id: int})\n  | Plain\n"
    );
    assert_eq!(fmt(&once), once);
}

#[test]
fn decorators_after_and_stay_on_its_line() {
    // R25 (D368): `and @deriving(Json) b = ...`.
    let messy = "@deriving(Json)\ntype rec a = {n: int, bs: array<b>}\n\
                 and   @deriving(Json)    @noShow b = {xs: array<a>}\n";
    let once = fmt(messy);
    assert_eq!(
        once,
        "@deriving(Json)\ntype rec a = {n: int, bs: array<b>}\n\
         and @deriving(Json) @noShow b = {xs: array<a>}\n"
    );
    assert_eq!(fmt(&once), once);
}

#[test]
fn doc_comments_stay_above_their_item() {
    let once = fmt(
        "/**\nAdds two numbers.\nThe second line.\n*/\nlet add = (a: int, b: int): int => a + b\n",
    );
    assert!(
        once.starts_with("/**\nAdds two numbers.\nThe second line.\n*/\nlet add"),
        "{once}"
    );
    assert_eq!(fmt(&once), once);
    assert_eq!(fmt("/** nowhere */\n"), "/** nowhere */\n");
    assert_eq!(
        fmt("/*** The module. */\nlet x = 1\n"),
        "/*** The module. */\nlet x = 1\n"
    );
    // Three slashes are a comment like two.
    assert_eq!(fmt("/// plain\nlet x = 1\n"), "/// plain\nlet x = 1\n");
}

#[test]
fn doc_comments_move_with_their_item() {
    let messy = "module Box = {\n/**\nThe value,\n  indented more.\n\non two lines.\n*/\nlet value = 1\n      /**\n       * In JSDoc style.\n       */\n      let other = 2\n}\n";
    let formatted = fmt(messy);
    insta::assert_snapshot!(formatted);
    idempotent("doc comments", &formatted);
}

#[test]
fn comments_stay_with_their_code() {
    insta::assert_snapshot!(fmt(r#"// The file's first comment.

/** Adds two numbers. */
let add = (a: int, b: int) => a + b    // same line, kept apart


// After two blank lines.
type color =
  | Red // warm
  | Blue
let main = () => {
  // first statement
  let xs = [
    1, // one
    2,
  ]
  let y = f(xs /* inside */) // after the call
  let z = g(/* first */ 1, 2)

  switch xs {
  // before a case
  | [] => 0 // empty
  | _ => 1
  }
  // at the end of the block
}
// at the end of the file
"#));
}

/// B10 (D242): a `/* ... */` inside the `${ }` of a template is kept, once,
/// beside the expression it stood next to.
#[test]
fn comments_inside_a_template_stay() {
    let formatted = fmt(r#"let a = `a ${  x /* c */  } b ${ /* d */  y  } c ${z}`
let b = `${/* first */ x + /* inside */ 1 /* last */} and ${f(x /* arg */, 2)}`
let c = `${x/* tight */} ${/* tight */x}`
let d = `no comment here: ${  n  }, and /* not a comment */ ${ m }`
let main = () => {
  let s = `total ${ n /* items */ }` // after the template
  s
}
"#);
    insta::assert_snapshot!(formatted);
    idempotent("template comments", &formatted);
}

#[test]
fn closures_hug_the_last_argument() {
    insta::assert_snapshot!(fmt(r#"let main = () => {
  items->Array.forEach(item => {
    Console.log(item)
    Console.log(item)
  })
  let updated = store->Store.update(id, todo => {...todo, title: title->Option.getOr(todo.title), done: true})
  run(1, x => x + 1)
  let total = shapes->Array.map(area)->Array.reduce(0.0, (a, b) => a + b)->Float.round->Float.toString
}
"#));
}

#[test]
fn parentheses_only_where_needed() {
    let cases = [
        ("let a = (1 + 2) * 3\n", "let a = (1 + 2) * 3\n"),
        ("let a = 1 + (2 * 3)\n", "let a = 1 + 2 * 3\n"),
        ("let a = a - (b - c)\n", "let a = a - (b - c)\n"),
        ("let a = (a - b) - c\n", "let a = a - b - c\n"),
        ("let a = (a < b) == c\n", "let a = (a < b) == c\n"),
        ("let a = -(-x)\n", "let a = -(-x)\n"),
        ("let a = (x => x)(1)\n", "let a = (x => x)(1)\n"),
        ("let a = (x->f)(1)\n", "let a = (x->f)(1)\n"),
        ("let a = (f(x))\n", "let a = f(x)\n"),
        (
            "let a = if ({x: 1}).x > 0 { 1 } else { 2 }\n",
            "let a = if ({x: 1}).x > 0 { 1 } else { 2 }\n",
        ),
        ("let a = !(x->f)\n", "let a = !x->f\n"),
        ("let f = (x) => x\n", "let f = x => x\n"),
        ("let a = try (try x)\n", "let a = try try x\n"),
        ("let a = (try x) ?? y\n", "let a = try x ?? y\n"),
        ("let a = (try x->f)->g\n", "let a = (try x->f)->g\n"),
        ("let a = try (x->f)\n", "let a = try x->f\n"),
        ("let a = try (x + y)\n", "let a = try (x + y)\n"),
        ("let a = (try x).y\n", "let a = (try x).y\n"),
        (
            "let a = try x catch { | A => 1 | _ => 0 }\n",
            "let a = try x catch {\n| A => 1\n| _ => 0\n}\n",
        ),
        (
            "let a = try (try x) catch { | _ => 0 }\n",
            "let a = try (try x) catch {\n| _ => 0\n}\n",
        ),
        ("let a = try  x ??  y\n", "let a = try x ?? y\n"),
        ("let a = a ?? (b ?? 0)\n", "let a = a ?? b ?? 0\n"),
        ("let a = (a ?? b) ?? 0\n", "let a = (a ?? b) ?? 0\n"),
        ("let a = (b || c) ?? d\n", "let a = (b || c) ?? d\n"),
        ("let a = b ?? (c && d)\n", "let a = b ?? (c && d)\n"),
        ("let a = (b ?? c) || d\n", "let a = (b ?? c) || d\n"),
        ("let a = (b ?? 0) > 1\n", "let a = (b ?? 0) > 1\n"),
        ("let a = b ?? (0 + 1)\n", "let a = b ?? 0 + 1\n"),
        ("let a = b ?? (x => x)\n", "let a = b ?? (x => x)\n"),
        (
            "let f = a => { let b = a ?? (return 1) }\n",
            "let f = a => {\n  let b = a ?? return 1\n}\n",
        ),
        (
            "let f = (g: (int => int)): (int => int) => g\n",
            "let f = (g: int => int): (int => int) => g\n",
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(fmt(input), expected, "for {input:?}");
    }
}

#[test]
fn return_on_the_last_line_goes() {
    assert_eq!(
        fmt("let f = (x: int) => {\n  if x > 0 { return 1 }\n  return x\n}\n"),
        "let f = (x: int) => {\n  if x > 0 { return 1 }\n  x\n}\n"
    );
    // A bare `return` stays: without it the block would end in a value.
    assert_eq!(
        fmt("let f = () => {\n  g()\n  return\n}\n"),
        "let f = () => {\n  g()\n  return\n}\n"
    );
}

#[test]
fn a_minus_does_not_go_on_from_the_line_before() {
    // `return -x` became `-x` after another statement, and `(-x)` lost its
    // parentheses: the formatter saw that the program had changed, and left
    // the file as it was.
    for text in [
        "let f = (x: int) => {\n  if x > 3 { return 2 }\n  return -x + 1\n}\n",
        "let f = (x: int) => {\n  let a = x\n  (-1)\n}\n",
        "let f = (x: int) => {\n  -x\n}\n",
        "let f = (x: int) => {\n  (-x)\n  g(-1)\n}\n",
    ] {
        let first = text.replace("  (-x)\n", "  -x\n");
        assert_eq!(fmt(text), first);
        assert_eq!(fmt(&first), first);
    }
    assert_eq!(
        fmt("let f = (x: int) => { return -x }\n"),
        "let f = (x: int) => {\n  -x\n}\n"
    );
}

#[test]
fn a_switch_inside_a_template_stays_on_its_line() {
    let text = "let f = r => `x ${switch r { | Some(n) => n | None => 0 }}`\n\
                let g = r => `x ${try r catch { | _ => 1 }}`\n";
    assert_eq!(fmt(text), text);
}

#[test]
fn patterns_in_parentheses_keep_them() {
    let text = "let f = v =>\n  switch v {\n  | A(x) | (B(x) | C(x)) => x\n  }\n";
    assert_eq!(fmt(text), text);
}

#[test]
fn literals_keep_their_spelling() {
    let text = "let a = (1_000, 0xff, 7i32, 1.5e3, \"tab\\t\\u{e9}\", 'x', '\\n')\n";
    assert_eq!(fmt(text), text);
    let template = "let t = `a ${ x + 1 } b ${y}`\n";
    assert_eq!(fmt(template), "let t = `a ${x + 1} b ${y}`\n");
}

#[test]
fn a_file_with_errors_is_not_formatted() {
    let Err(FormatError::Syntax(errors)) = format(&SourceFile::new("bad.hex", "let = 1\n")) else {
        panic!("formatted a file with errors");
    };
    assert!(!errors.is_empty());
}

#[test]
fn traits_come_out_in_one_layout() {
    // T98: a trait's declarations, one per line, with their comments.
    let messy = "/** Things that describe themselves. */\n\
                 pub trait Describe = {\n  // The text shown to people.\n  \
                 let describe:   self=>string\n  \
                 let named : (self, string) => self   // a copy with a name\n}\n\
                 trait Container<'a,'b> = { let first: self => option<'a>\n\
                 let pairs: self => array<('a, 'b)>\n}\n";
    let formatted = fmt(messy);
    insta::assert_snapshot!(formatted);
    idempotent("traits", &formatted);
}

#[test]
fn impls_come_out_in_one_layout() {
    // T99: an `impl` with `where` on its type's variables.
    let messy = "impl Describe for box<'a>   where 'a:Show = {\n\
                 let describe = b =>  `box ${b.value}`\n}\n";
    let formatted = fmt(messy);
    insta::assert_snapshot!(formatted);
    idempotent("impls", &formatted);
}

#[test]
fn derives_come_out_in_one_layout() {
    // T406: a derive's head, its `where`, its attributes and operations.
    let messy = "/** Writes a record as JSON. */\n\
                 pub   derive Encode for   record where 'field:Encode = {\n\
                 @attribute(Field)   let hide = ()\n\
                 let encode = value =>   Json.object(Fields.map(value, f => (f.name, Encode.encode(f.value))))\n}\n\
                 derive Encode for variant = { let encode = v => Json.null }\n";
    let formatted = fmt(messy);
    insta::assert_snapshot!(formatted);
    idempotent("derives", &formatted);
}

#[test]
fn labeled_attribute_arguments_come_out_in_one_layout() {
    // T458: labeled arguments of a decorator after its positional ones.
    let messy = "@deriving(Validate)\n@title( ~name = \"Form\" )\n\
                 type form = {@min( 1,~message=\"too small\" ) a: int, @max(9 , ~code = 2) b: int}\n";
    let formatted = fmt(messy);
    insta::assert_snapshot!(formatted);
    idempotent("labeled attributes", &formatted);
}

#[test]
fn constructor_docs_stay_above_their_bar() {
    // FV13b: a documented constructor is on a line of its own, its doc on
    // the lines above its `|`. A doc after the `|` moves above it; a blank
    // line under a doc, which keeps it from documenting, stays.
    let messy = "\
pub type status = /** Nothing is paid yet. */ Cart | /** Asked to charge. */ AwaitingPayment | Paid
type t =
      /**
       * Two
       * lines.
       */
  | A(int) /** On the next. */ | B({x: int}) // after B
  | /** After the bar. */ C

  /** Detached. */

  | D
type route = /** Home. */ @Http.Route.get(\"/\") Home | @Http.Route.get(\"/a\") /** Not a doc. */ About
type plain = A | B
";
    let once = fmt(messy);
    insta::assert_snapshot!(once);
    idempotent("constructor docs", &once);
    let parsed = parse(&SourceFile::new("once.hex", &once));
    let warnings: Vec<_> = parsed.diagnostics.iter().map(|d| &d.message).collect();
    // Only "Detached." and "Not a doc." document nothing, as before.
    assert_eq!(warnings.len(), 2, "{once}");
}

#[test]
fn where_clauses_break_past_eighty_columns() {
    // FV41: a `where` that fits stays, including a line of exactly 80. One
    // that would pass 80 breaks before `where`. Bounds that still would
    // not fit break onto their own lines. A body that already ends the
    // line, such as `if`, leaves the clause where it was.
    let stays = "\
let short = (x: 'a): 'a where 'a: Ord => x
impl Describe for box<'a> where 'a: Show = {
  let describe = b => b
}
impl Rename for Map.t<'k, 'v> where 'k: Rename, 'k: Eq, 'k: Hash, 'v: Rename = {
  let rename = (x, f) => x
}
pub let sort: array<'a> => array<'a> where 'a: Ord
pub let min = (a: 'a, b: 'a): 'a where 'a: Ord =>
  if compare(b, a) < 0 { b } else { a }
";
    assert_eq!(fmt(stays), stays);
    idempotent("where that fits", stays);

    let before = "\
let f = (): report<'s, 'a, 'e> where 's: Hash, 's: Eq, 's: Show, 'a: Show, 'e: Show => s
impl Symmetry for Map.t<'k, 'v> where 'k: Symmetry, 'k: Eq, 'k: Hash, 'v: Symmetry = {
  let rename = (x, f) => x
}
pub let sort: array<'a, 'b, 'c> => array<'a, 'b, 'c> where 'a: Ord, 'b: Eq, 'c: Show
";
    let broken = "\
let f = (): report<'s, 'a, 'e>
  where 's: Hash, 's: Eq, 's: Show, 'a: Show, 'e: Show => s
impl Symmetry for Map.t<'k, 'v>
  where 'k: Symmetry, 'k: Eq, 'k: Hash, 'v: Symmetry = {
  let rename = (x, f) => x
}
pub let sort: array<'a, 'b, 'c> => array<'a, 'b, 'c>
  where 'a: Ord, 'b: Eq, 'c: Show
";
    assert_eq!(fmt(before), broken, "{}", fmt(before));
    idempotent("where that breaks", broken);

    let many = "let f = (): report<'s, 'a, 'e> where 's: Hash, 's: Eq, 's: Show, 'a: Show, 'e: Show, 'o: Eq, 'o: Show, 'x: Ord => s\n";
    let each = "\
let f = (): report<'s, 'a, 'e>
  where 's: Hash,
  's: Eq,
  's: Show,
  'a: Show,
  'e: Show,
  'o: Eq,
  'o: Show,
  'x: Ord => s
";
    assert_eq!(fmt(many), each, "{}", fmt(many));
    idempotent("where bounds", each);
}

#[test]
fn an_empty_record_keeps_its_form() {
    // T429 (D331 (1)): `{}` that builds a record whose fields are all
    // optional is written as it was, not as `{q: ?None}` or `()`.
    let text =
        "let link = Http.href(Search({}))\nlet o: opts = {}\nlet n = render({})\nlet u = {}\n";
    assert_eq!(fmt(text), text);
}

#[test]
fn a_template_across_lines_keeps_its_text() {
    // D325 (T446): `hex fmt` leaves the text of a template string as
    // written, line breaks, indentation and trailing spaces included, and
    // a call that takes one stays on its line; the code in `${ }` is
    // formatted as before.
    let text = "let page = (name: string) => {\n  let body = `<main>\n  <h1>${String.length(name)   + 1}</h1>  \n</main>`\n  Console.log(`a\n    b`)\n  body\n}\n";
    let once = fmt(text);
    insta::assert_snapshot!(once);
    idempotent("template across lines", &once);
}
