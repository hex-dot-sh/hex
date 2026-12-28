# Coming from Rust

This page is for people who write Rust. It says what Hex keeps, what it leaves out, and which lessons of the tour to read.

## What you already know

Hex has `let` and `let mut`, `option` and `result`, `try x` for `x?`, enums with data, a `match` that must cover every case, traits, and generics that the compiler copies out for each type. A panic stops the task it happens in. In `main`, it ends the program with status 101.

| Rust | Hex |
| --- | --- |
| `let x = 1` | `let x = 1` |
| `let mut x = 1` | `let mut x = 1` |
| `fn area(w: i64, h: i64) -> i64` | `let area = (w: int, h: int): int =>` |
| `struct User {name: String}` | `type user = {name: string}` |
| `enum Shape {Circle(f64), Dot}` | `type shape = Circle(float) \| Dot` |
| `match shape {...}` | `switch shape {...}` |
| `Option<T>`, `Result<T, E>` | `option<'a>`, `result<'a, 'e>` |
| `Vec<T>`, `HashMap<K, V>` | `array<'a>`, `Map` |
| `&str`, `String` | `string` |
| `xs.iter().map(f).collect()` | `xs->Array.map(f)` |
| `format!("a{name}")` | `` `a${name}` `` |
| `#[derive(PartialEq, Ord, Hash, Debug)]` | nothing, every type has them |
| `#[derive(Serialize, Deserialize)]` | `@deriving(Json)` |
| `use crate::geometry::area` | `Geometry.area`, with no `use` |
| `async fn`, `.await` | a plain function, a plain call |
| `tokio::join!(a(), b())` | `Task.both(a, b)` |
| `Arc<Mutex<T>>` | `Shared` |
| `mpsc::sync_channel(n)` | `Channel.bounded(n)` |
| `cargo build`, `cargo test` | `hex build`, `hex test` |

## No borrowing

There is no `&`, no `&mut`, no lifetime and no move. A value given to a function or to a second name can still be used. Hex counts the uses of a value and frees it after the last one.

```rust
let xs = vec![1, 2, 3];
let ys = xs;
total(&xs);   // error: borrow of moved value
```

```hex
let total = (xs: array<int>): int => xs->Array.reduce(0, (sum, x) => sum + x)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let xs = [1, 2, 3]
  let ys = xs
  Console.log(total(xs))
  Console.log(total(ys))
  Console.log(xs)
  Ok()
}
```

```text
6
6
[1, 2, 3]
```

## A change is for one name

`let mut` lets a name change its value. The change is for that name only. Another name that held the same array keeps what it had, and the copy is made only when it is needed.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut a = [1, 2, 3]
  let b = a
  a[0] = 9
  a->Array.push(4)
  Console.log(a)
  Console.log(b)
  Ok()
}
```

```text
[9, 2, 3, 4]
[1, 2, 3]
```

So there is no `Rc<RefCell<T>>` and no `clone()` to write. Two parts of a program cannot change one value, except through `Shared`, at the end of this page.

## Nothing to derive for `==`

Every type has `Eq`, `Ord`, `Hash` and `Show`, made from its fields. A record can be compared, ordered, printed and used as a key of a `Map` with no line above it.

```hex
type point = {x: int, y: int}

type level = Low | Mid | High

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let p = {x: 1, y: 2}
  Console.log(p == {x: 1, y: 2})
  Console.log(p < {...p, y: 5})
  Console.log(Low < High)
  let names = Map.fromEntries([(p, "start")])
  Console.log(names->Map.get({x: 1, y: 2}))
  let nan = 0.0 / 0.0
  Console.log(nan == nan)
  Ok()
}
```

```text
true
true
true
Some("start")
true
```

The last line is not what Rust says: in Hex a NaN is equal to a NaN, so a `float` can be a key.

Your own traits are `trait` and `impl`, and a generic function asks for one with `where 'a: Describe`. There are no trait objects (`dyn`) and no associated types. A list of different things is an array of a variant.

## `try` and `From`

`try x` works as `x?` in Rust, and `try x catch { ... }` matches the error in place. `@deriving(From)` on an error type writes the `From` for every case that wraps another error.

```hex
type parseError = NotNumber(string)

type rangeError = TooLow(int)

@deriving(From)
type portError = Parse(parseError) | Range(rangeError)

let parse = (text: string): result<int, parseError> =>
  Int.parse(text)->Option.okOr(NotNumber(text))

let check = (n: int): result<int, rangeError> =>
  if n < 1024 {
    Error(TooLow(n))
  } else {
    Ok(n)
  }

let port = (text: string): result<int, portError> => {
  let n = try parse(text)
  let ok = try check(n)
  Ok(ok)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(port("8080"))
  Console.log(port("abc"))
  Console.log(port("80"))
  Ok()
}
```

```text
Ok(8080)
Error(Parse(NotNumber("abc")))
Error(Range(TooLow(80)))
```

`Error.t` is the error for a program with no error types of its own, as `anyhow::Error` is. Any error converts into it with `try`.

## One `int`, one `string`

`int` is 64 bits and signed, and `float` is 64 bits. There is no `usize`, and no `&str` beside `String`. An `int` that overflows panics in every build, also in a release build.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let big = 9223372036854775807
  Console.log(Int.checkedAdd(big, 1))
  Console.log(Int.checkedAdd(1, 1))
  Ok()
}
```

```text
None
Some(2)
```

## No async

There is no `async`, no `.await`, no `Send` and no `'static` to satisfy. A function that waits is called like any other, and the runtime runs other tasks while it waits. `Shared` does the work of `Arc<Mutex<T>>`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let hits = Shared.make(0)
  Task.scope(s => {
    for _ in 1 to 100 {
      s->Task.spawn(() => {
        let _ = hits->Shared.update(n => n + 1)
      })
    }
  })
  Console.log(hits->Shared.get)
  Ok()
}
```

```text
100
```

A scope ends when every task in it has ended, so no task is left running. A program with a data race does not build.

## What is not there

- No lifetimes, no borrow checker and no `unsafe`.
- No `impl` blocks with methods. Functions live in modules, and `->` chains them.
- No macros. A derive is written in Hex, from the fields of a type: see [Your own derive](/learn/your-own-derive).
- No `use` and no `mod`. A file is a module, used by its name.

## What to read

Skim these, they are close to Rust: [Variants](/learn/variants), [Option](/learn/option), [Results and errors](/learn/results), [Pattern matching](/learn/patterns), [Generics](/learn/generics), [Traits](/learn/traits).

Read these, they are where Hex differs: [Values](/learn/values), [Strings](/learn/strings), [Pipe](/learn/pipe), [Records](/learn/records), [Changing data](/learn/changing-data), [Modules](/learn/modules), [Tasks](/learn/tasks), [Shared data and channels](/learn/shared-and-channels), [Panics](/learn/panics).

To call a crate from Hex, read [Code in Rust](/learn/rust).
