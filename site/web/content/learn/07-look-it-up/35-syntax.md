# Syntax at a glance

This page is for looking things up. It has all of the syntax of Hex, with few words. Each part names the lesson that explains it.

## Names and comments

| Written | Is |
| --- | --- |
| `count`, `parseUser` | a value, a function, a field or a type: a small first letter |
| `Some`, `Http`, `Eq` | a constructor, a module or a trait: a capital first letter |
| `'a`, `'err` | a type variable |
| `~port` | a labeled argument |
| `_`, `_args` | a name that is not used |
| `// to the end of the line` | a comment |
| `/* a block /* can hold another */ */` | a comment |
| `/** text */` | the docs of the item below it, in Markdown |
| `/*** text */` | the docs of the module, before its first item |

There are no semicolons. A line ends an expression, unless the line ends with an operator or `->`, or the next line starts with one.

These words are taken:

```text
and as break catch continue derive downto else false for
if impl in include let module mut opaque open pub rec
return self switch to trait true try type where while
```

## Literals

| Type | Written |
| --- | --- |
| `int` | `42`, `1_000_000`, `0xff`, `0o17`, `0b1010` |
| `i8` `i16` `i32` `i64` `i128` | `42i8`, `7i32` |
| `u8` `u16` `u32` `u64` `u128` | `255u8`, `0xffu32` |
| `float` | `3.14`, `1e9`, `2.5e-3` |
| `f32` | `1.5f32` |
| `bool` | `true`, `false` |
| `char` | `'a'`, `'\n'`, `'\u{1F600}'` |
| `string` | `"hi"`, and text with values in it: `` `total: ${n}` `` |
| `unit` | `()` |
| `array<int>` | `[1, 2, 3]` |
| a tuple, `(int, string)` | `(1, "a")` |
| a record | `{id: 1, name: "Ada"}` |
| `option<int>` | `Some(1)`, `None` |
| `result<int, string>` | `Ok(1)`, `Error("no")` |

`\n`, `\t`, `\\`, `\"`, `\'` and `\u{...}` are the escapes. Text in backticks may span lines; there, a backslash also goes before a backtick or a `$`.

Lessons: [Numbers and booleans](/learn/numbers), [Strings](/learn/strings).

## Operators

From the tightest to the loosest:

| Operators | Meaning |
| --- | --- |
| `f(x)` `a.b` `a[i]` `x->f(a)` | call, field, index, pipe |
| `-x` `!x` | minus, not |
| `*` `/` `%` `*%` | times, divide, remainder, times that wraps |
| `+` `-` `+%` `-%` | plus, minus, and the two that wrap |
| `==` `!=` `<` `<=` `>` `>=` | compare by contents; they do not chain |
| `&&` | and |
| `\|\|` | or |
| `=` | change a `let mut` name, a `mut` field or an index |

- `x->f(a)` is `f(x, a)`. The first row goes left to right, and `try` takes the whole chain: `try x->f(a)` is `try (x->f(a))`.
- Both sides of an operator have the same type. Nothing converts on its own.
- There is no operator that joins text or arrays: write `` `${a}${b}` `` or `Array.concat`.
- There are no operators on bits: `Int` has functions for them.
- Arguments and fields are evaluated from left to right.

Lessons: [Numbers and booleans](/learn/numbers), [The pipe](/learn/pipe).

## Bindings

```hex
type user = {name: string, mut age: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let port: int = 8080
  let port = port + 1
  let (host, path) = ("hex.sh", "/docs")
  let ada = {name: "Ada", age: 36}
  let {name, age} = ada
  let total = {
    let base = 100
    base + age
  }
  let mut grown = ada
  grown.age = grown.age + 1
  let mut items = [1, 2, 3]
  items[0] = 10
  items->Array.push(4)
  Console.log(`${host}${path} ${port} ${name} ${total}`)
  Console.log(grown)
  Console.log(items)
  Ok()
}
```

```text
hex.sh/docs 8081 Ada 136
{name: "Ada", age: 37}
[10, 2, 3, 4]
```

- `let` never changes. A later `let` with the same name hides the earlier one.
- A block `{ ... }` has the value of its last line.
- `let mut` can be changed, and no other name ever sees the change.
- `let rec f = ... and g = ...` makes functions that call themselves or each other.
- `let Some(x) = found else { return None }` takes a pattern that may not match. The `else` block has to leave.

Lessons: [Values](/learn/values), [Changing data](/learn/changing-data).

## Functions

```hex
let area = (w: float, h: float): float => w * h
let greet = (~name, ~greeting="Hello") => `${greeting}, ${name}`
let size = (~unit: option<string>=?) => `10 ${unit ?? "px"}`
let max = (a: 'a, b: 'a): 'a where 'a: Ord => if a > b { a } else { b }
let add = (a: int, b: int): int => a + b
let doubled = (mut xs: array<int>): array<int> => {
  xs->Array.push(xs->Array.length)
  xs
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let add10 = add(10, ...)
  Console.log(area(2.0, 3.5))
  Console.log(greet(~name="Ada"))
  Console.log(size())
  Console.log(max("a", "b"))
  Console.log(add10(5))
  Console.log([("a", 1), ("b", 2)]->Array.map(((k, v)) => `${k}${v}`))
  Console.log(doubled([7, 8]))
  Ok()
}
```

```text
7.0
Hello, Ada
10 px
b
15
["a1", "b2"]
[7, 8, 2]
```

- The order is: the parameters, the type of the result, then `where` with the traits.
- `~greeting="Hello"` has a default, and `~unit: option<string>=?` may be left out.
- `f(10, ...)` gives a function of the arguments that are left. In a pipe, `_` says where the value goes: `x->f(a, _)`.
- The type of a function is `(int, int) => int`, and of one with no arguments `() => int`.
- A call in the last place never grows the stack, so recursion can stand for a loop.

Lessons: [Functions](/learn/functions), [Generics](/learn/generics).

## Control flow

```hex
let firstBig = (xs: array<int>): option<int> => {
  for x in xs {
    if x > 10 { return Some(x) }
  }
  None
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let n = 3
  let sign = if n < 0 { "minus" } else if n == 0 { "zero" } else { "plus" }
  Console.log(sign)
  for i in 1 to 3 { Console.log(i) }
  for i in 2 downto 1 { Console.log(i) }
  let mut left = 5
  while true {
    left = left - 1
    if left == 3 { continue }
    if left == 0 { break }
  }
  Console.log(firstBig([4, 12, 30]))
  Ok()
}
```

```text
plus
1
2
3
2
1
Some(12)
```

- `if` and `switch` give a value, and every branch has the same type. An `if` with no `else` gives `()`.
- `for x in xs` goes over an array, a `Map`, a `Set`, a range or a channel. `a to b` holds both ends.
- `return` leaves the nearest function, also a small one passed to `Array.map`.

Lesson: [Choices and loops](/learn/choices).

## Patterns

| Pattern | Matches |
| --- | --- |
| `0`, `"GET"`, `'a'` | that value |
| `_` | anything |
| `n` | anything, and names it |
| `Some(x)`, `Circle({radius})` | that case |
| `(0, y)` | a tuple |
| `{name, age: 18}` | a record; the other fields do not matter |
| `[a, b]` | an array of two |
| `[first, ...rest]` | an array of one or more |
| `1..9`, `'a'..'z'` | a range, both ends in it |
| `Get \| Head` | either one |
| `Some(x) as whole` | the pattern, and names the whole value |
| `n if n > 10` | the pattern, when the condition holds too |

A `switch` that misses a case does not build, and the error names the case.

Lesson: [Patterns](/learn/patterns).

## Types

| Written | Is |
| --- | --- |
| `type id = int` | another name for a type |
| `type user = {id: int, mut name: string, age?: int}` | a record; `mut` may change, `?` may be left out |
| `type admin = {...user, perms: array<string>}` | a record with the fields of another one |
| `type shape = Circle({radius: float}) \| Square(float) \| Empty` | a variant |
| `type rec tree<'a> = Leaf \| Node(tree<'a>, 'a, tree<'a>)` | a type that holds itself |
| `type rec a = ... and b = ...` | types that hold each other |
| `opaque type token = string` | a type whose inside only its module sees |

- `{...ada, name: "Eve"}` is a copy of a record with one field changed.
- `{name, id: 7}` is short for `{name: name, id: 7}`. One name alone, `{name}`, is a block.
- `age: ?maybe` gives an optional field an `option` that you have.
- `a[i]` is an `option`: `None` outside the array. `a[i] = v` outside it is a panic.
- When two types have a constructor of one name, the type that is expected chooses. `let x: align = Center` says which.

Lessons: [Records](/learn/records), [Variants](/learn/variants).

## Errors

| Written | Does |
| --- | --- |
| `try x` | gives the value of an `Ok`, or returns the error from this function |
| `try x catch { \| E => v }` | gives the value of an `Ok`, or the case for the error |
| `try opt->Option.okOr(err)` | the same for an `option` |
| `return Error(e)` | leaves with an error |
| `try r->Error.context("reading")` | adds what the program was doing |
| `panic("why")` | stops this task: for bugs only |

`try` turns the error into the error type of the function, when `@deriving(From)` or an `impl From` says how. `main` that returns an `Error` prints it and ends with status 1, and a panic in `main` with status 101.

Lessons: [Results and errors](/learn/results), [Panics](/learn/panics).

## Modules

Each file is a module, named after the file: `src/net/Http.hex` is `Http`. There is no `import`.

| Written | Seen by |
| --- | --- |
| `let x` | this file |
| `pub(package) let x` | this package |
| `pub let x` | every package that uses this one |
| `pub opaque type t` | everyone sees the name, and only this file the inside |

`module Vec = { ... }` is a module inside a file. `open Vec` brings its names into scope, and `include Vec` copies its items into this module.

A name is looked for in your package, then in `hex.toml`, then in the modules built into Hex, then in the core modules.

Lessons: [Modules](/learn/modules), [Dependencies](/learn/dependencies).

## Traits

```hex
trait Area = {
  let area: self => float
}

type square = {side: float}

impl Area for square = {
  let area = s => s.side * s.side
}

let double = (x: 'a): float where 'a: Area => Area.area(x) * 2.0

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(double({side: 3.0}))
  Ok()
}
```

```text
18.0
```

| Trait | Gives | Who has it |
| --- | --- | --- |
| `Eq` | `==`, `!=` | every type but functions |
| `Ord` | `<`, `<=`, `>`, `>=`, `compare` | every type but functions |
| `Hash` | a key of a `Map` or a `Set` | every type but functions |
| `Show` | `${}` and `Console.log` | every type |
| `Num` | `+`, `-`, `*`, `/`, `%` | the numbers, and types with an `impl` |
| `Iterable` | `for x in` | collections, and types with an `impl` |
| `From` | the conversion that `try` does | `@deriving(From)`, or an `impl` |

An `impl` lives in the module of the trait or of the type. `@noEq`, `@noShow` and `@noWildcard` above a type take away its comparing, its printing, and the `_` in a `switch` over it.

Lessons: [Traits](/learn/traits), [Built-in traits](/learn/built-in-traits).

## hex.toml

| Section | Keys | For |
| --- | --- | --- |
| `[package]` | `name`, `version`, `hex` | the package, and the version of Hex it is written in |
| `[dependencies]` | a line for each package | from a registry, a folder or git |
| `[workspace]` | `members` | several packages in one repository |
| `[workspace.dependencies]` | a line for each package | a version written once for all members |
| `[modules]` | `Name = "hex/path"` | another name for a built-in module |
| `[build]` | `tzdata = true` | puts the time zones into the binary |
| `[scripts]` | `name = "command"` | commands for `hex run` |
| `[registry]` | `path` or `url` | where packages come from |
| `[native]` | `crate` | code in Rust |

Lessons: [Dependencies](/learn/dependencies), [Rust](/learn/rust).

A corner that is not on this page is in the [full specification](https://github.com/hex-dot-sh/hex/blob/main/docs/spec/reference.md), which the compiler is written from.

Next: derives and attributes.
