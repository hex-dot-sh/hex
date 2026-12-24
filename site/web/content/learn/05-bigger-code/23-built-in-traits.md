# Built-in traits

`Eq`, `Ord`, `Hash` and `Show` come with every type, made from its fields. An `impl` replaces one of them for a type. The other built-in traits, `Num`, `Iterable` and `From`, are given to a type the same way.

## Equal by id

Two users are the same user when the id is the same, whatever the name says now.

```hex
type user = {id: int, name: string}

impl Eq for user = {
  let equal = (a, b) => a.id == b.id
}

impl Hash for user = {
  let hash = u => u.id
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let ada = {id: 1, name: "Ada"}
  let renamed = {id: 1, name: "Ada L."}
  Console.log(ada == renamed)
  let seen = Set.fromArray([ada, renamed])
  Console.log(seen->Set.size)
  Ok()
}
```

```text
true
1
```

A type with its own `Eq` loses the `Ord` and `Hash` that were made for it. Values that are equal must hash the same, and Hex cannot know your rule. So `impl Hash` is written too before a `user` goes in a `Set` or is a key of a `Map`. Without it, the build stops and says so.

## Order by name

`impl Ord` gives one function, `compare`. It returns -1, 0 or 1. `<`, `>` and sorting all use it.

```hex
type user = {id: int, name: string}

impl Ord for user = {
  let compare = (a, b) => compare(a.name, b.name)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let users = [{id: 1, name: "Linus"}, {id: 2, name: "Ada"}]
  Console.log(users->Array.toSorted(compare))
  Console.log({id: 9, name: "Ada"} < {id: 1, name: "Linus"})
  Ok()
}
```

```text
[{id: 2, name: "Ada"}, {id: 1, name: "Linus"}]
true
```

`==` still looks at every field here. Only the order changed.

## How a value prints

`impl Show` says what `Console.log` and `${}` print.

```hex
type money = {cents: int}

impl Show for money = {
  let show = m => {
    let rest = (m.cents % 100)->Int.toString->String.padStart(2, "0")
    `$${m.cents / 100}.${rest}`
  }
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let price = {cents: 1250}
  Console.log(price)
  Console.log(`Total: ${price}`)
  Console.log([price, {cents: 5}])
  Ok()
}
```

```text
$12.50
Total: $12.50
[$12.50, $0.05]
```

The array prints its items with the same `show`.

## Arithmetic

`Num` is the trait behind `+`, `-`, `*`, `/`, `%` and the minus in front of a value. A type with an `impl Num` uses all of them. There are no other operators to define.

```hex
type vec = {x: int, y: int}

impl Num for vec = {
  let add = (a, b) => {x: a.x + b.x, y: a.y + b.y}
  let subtract = (a, b) => {x: a.x - b.x, y: a.y - b.y}
  let multiply = (a, b) => {x: a.x * b.x, y: a.y * b.y}
  let divide = (a, b) => {x: a.x / b.x, y: a.y / b.y}
  let remainder = (a, b) => {x: a.x % b.x, y: a.y % b.y}
  let negate = a => {x: -a.x, y: -a.y}
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a = {x: 1, y: 2}
  let b = {x: 10, y: 20}
  Console.log(a + b)
  Console.log(b - a)
  Console.log(-a)
  Console.log([a, b, b]->Array.reduce({x: 0, y: 0}, (sum, v) => sum + v))
  Ok()
}
```

```text
{x: 11, y: 22}
{x: 9, y: 18}
{x: -1, y: -2}
{x: 21, y: 42}
```

All six functions are needed. Both sides of an operator have the same type, so a `vec` times an `int` stays a plain function.

## A type that `for` can walk

`for x in` works on any type with `Iterable`. The `impl` gives the items as an array.

```hex
type team = {lead: string, members: array<string>}

impl Iterable<string> for team = {
  let toArray = t => Array.concat([t.lead], t.members)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let team = {lead: "Ada", members: ["Linus", "Grace"]}
  for name in team {
    Console.log(name)
  }
  Ok()
}
```

```text
Ada
Linus
Grace
```

## Errors that `?` converts

`?` turns one error type into another through `From`. `@deriving(From)` writes the `impl` when the new error only wraps the old one. Write it by hand when it does more.

```hex
type parseError = Empty | NotANumber(string)

type appError = BadInput(string)

impl From<parseError> for appError = {
  let from = e =>
    switch e {
    | Empty => BadInput("nothing to read")
    | NotANumber(text) => BadInput(`"${text}" is not a number`)
    }
}

let parse = (text: string): result<int, parseError> =>
  if text == "" {
    Error(Empty)
  } else {
    Int.parse(text)->Option.okOr(NotANumber(text))
  }

let double = (text: string): result<int, appError> => {
  let n = parse(text)?
  Ok(n * 2)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(double("21"))
  Console.log(double("x"))
  Console.log(double(""))
  Ok()
}
```

```text
Ok(42)
Error(BadInput("\"x\" is not a number"))
Error(BadInput("nothing to read"))
```

`parse` fails with a `parseError`. The `?` in `double` calls `from`, so `double` fails with an `appError`.

## Turning one off

`@noShow` above a type hides its values when they are printed. It is for secrets, which should not land in a log.

```hex
@noShow
type token = {value: string}

type login = {user: string, token: token}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let l = {user: "ada", token: {value: "s3cret"}}
  Console.log(l)
  Console.log(`${l.token}`)
  Ok()
}
```

```text
{user: "ada", token: <hidden>}
<hidden>
```

`@noEq` takes away `==`, the order and the hash. This does not build:

```hex ignore
@noEq
type handle = {id: int}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log({id: 1} == {id: 1})
  Ok()
}
```

```text
error: cannot use `==` on `handle`
 --> main.hex:5:15
  |
5 |   Console.log({id: 1} == {id: 1})
  |               ^^^^^^^ `handle` does not implement `Eq`
```

## A switch that names every case

`_` in a `switch` also matches the cases that are added later. `@noWildcard` on a variant forbids it, so a new case makes the build stop at every `switch` that must be read again. This does not build:

```hex ignore
@noWildcard
type status = Cart | Paid | Shipped

let label = (s: status): string =>
  switch s {
  | Cart => "in the cart"
  | _ => "ordered"
  }
```

```text
error: this `_` covers `status`, which is marked `@noWildcard`
 --> main.hex:7:5
  |
7 |   | _ => "ordered"
  |     ^ this swallows `Paid` and `Shipped`
```

Write `| Paid | Shipped => "ordered"` and it builds.

## Rules

- A program has one `impl` of a trait for a type.
- The `impl` is in the module of the type, or in the module of the trait.

The exact rules are in the reference: [Traits](/reference/8-traits).

Next: deriving.
