//! The programs of the proof in `proof/` (`HexCore/Examples.lean` and
//! `HexCore/Counterexample.lean`), in Hex: the type checker says of each
//! what the rules proved there say. And the places where the checker is
//! stricter than those rules, so that a change of either shows.

use hex_syntax::{parse, SourceFile};
use hex_types::{check, resolve};

/// The errors of `text`, by their first lines.
fn errors(text: &str) -> Vec<String> {
    let file = SourceFile::new("test.hex", text);
    let module = parse(&file).module;
    let mut res = resolve(&module);
    let checked = check(&module, &mut res);
    (res.diagnostics.iter().chain(&checked.diagnostics))
        .map(|d| d.message.clone())
        .collect()
}

fn accepts(text: &str) {
    assert_eq!(errors(text), Vec::<String>::new(), "{text}");
}

fn refuses(text: &str, message: &str) {
    let errors = errors(text);
    assert!(
        errors.iter().any(|e| e.contains(message)),
        "wanted `{message}`, got {errors:?} for {text}"
    );
}

/// `example1` and `example2`.
#[test]
fn what_the_proof_gives_a_type_is_accepted() {
    accepts(
        r#"
type rec list<'a> = Nil | Cons('a, list<'a>)
let rec map = (f, xs) =>
  switch xs {
  | Nil => Nil
  | Cons(x, rest) => Cons(f(x), map(f, rest))
  }
let main = () => {
  let id = x => x
  let s = Shared.make(map(id, Cons(1, Nil)))
  let _ = s->Shared.update(l =>
    switch l {
    | Cons(x, _) if x < 1 => return Nil
    | _ => l
    })
  (s->Shared.get, map(x => x < 2, Cons(1, Nil)), id("a"))
}
"#,
    );
    accepts(
        r#"
let twice = f => {
  f()
  f()
}
let main = () => {
  let mut n = [0]
  let old = n
  let mut i = 0
  while i < 2 {
    twice(() => n->Array.push(i))
    i = i + 1
  }
  n[0] = 9
  let seen = () => n
  n = []
  (old, seen(), n)
}
"#,
    );
}

/// `hole`, `noRestriction` and `outlives`: with the rule each is about left
/// out they have a type, and get stuck.
#[test]
fn what_would_get_stuck_is_refused() {
    refuses(
        r#"
let read = x => {
  let s = Shared.make([x])
  let get = () => s->Shared.get
  if get()->Array.unsafeGet(0) { () } else { () }
}
let main = () => read(1)
"#,
        "mismatched types",
    );
    refuses(
        r#"
let main = () => {
  let s = Shared.make([])
  let _ = s->Shared.update(_ => [1])
  if s->Shared.get->Array.unsafeGet(0) { () } else { () }
}
"#,
        "mismatched types",
    );
    refuses(
        r#"
let count = () => {
  let mut n = 0
  () => {
    n = n + 1
    n
  }
}
let main = () => count()()
"#,
        "a closure kept as a value cannot change `n`",
    );
}

/// The rules of the proof accept these, and rightly; Hex does not. Each is a
/// program that Hex could run, so the difference costs a feature and no
/// safety.
#[test]
fn where_the_checker_is_stricter_than_it_must_be() {
    // Another name for a function that only runs its closure.
    refuses(
        r#"
let run = (f: () => unit) => f()
let main = () => {
  let mut n = 0
  let r = run
  r(() => n = n + 1)
}
"#,
        "cannot tell whether `r` runs this closure on the spot",
    );
    // A change inside the argument of a change of the same variable.
    refuses(
        r#"
let main = () => {
  let mut xs = [0]
  xs->Array.push({
    xs->Array.push(1)
    2
  })
}
"#,
        "`xs` cannot be changed while `Array.push` is changing it",
    );
    // A generic function that reads a variable: the compiler makes a generic
    // value again at each use, and the variable may be another by then.
    refuses(
        r#"
let main = () => {
  let mut x = 1
  let f = y => (x, y)
  x = 2
  let _ = f(1)
  f("s")
}
"#,
        "mismatched types",
    );
}
