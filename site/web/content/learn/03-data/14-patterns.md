# Pattern matching

`switch` looks at the shape of a value. A pattern says what shape it wants, and may take parts of the value out at the same time. You have used some patterns already; this lesson has the rest.

The cases are tried from the top, and the first that matches is used. The compiler checks that every possible value has a case.

## Which pattern for what

| Pattern | Example | Matches |
| --- | --- | --- |
| Literal | `0`, `"GET"`, `'a'` | that exact value |
| Wildcard | `_` | anything, and uses nothing |
| Name | `n` | anything, and calls it `n` |
| Constructor | `Some(x)`, `Rgb(r, g, b)` | that case of a variant |
| Tuple | `(0, y)` | a tuple, place by place |
| Record | `{name, age: 18}` | a record, by field; other fields are ignored |
| Array | `[a, b]`, `[first, ...rest]` | an exact length, or the first items and the rest |
| Range | `1..9` | an integer or char in the range, both ends included |
| Or | `Red \| Green` | either side |
| Alias | `Some(x) as whole` | the pattern, and the whole value too |

## Variants, with data inside

```hex
type color = Red | Green | Blue | Rgb(int, int, int)

let kind = (c: color): string =>
  switch c {
  | Red | Green | Blue => "named"
  | Rgb(0, 0, 0) => "black"
  | Rgb(r, _, _) if r > 200 => "reddish"
  | Rgb(_, _, _) => "custom"
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(kind(Green))
  Console.log(kind(Rgb(0, 0, 0)))
  Console.log(kind(Rgb(250, 1, 1)))
  Console.log(kind(Rgb(1, 2, 3)))
  Ok()
}
```

```text
named
black
reddish
custom
```

- `Red | Green | Blue` shares one answer between three cases.
- `Rgb(0, 0, 0)` has literals inside the constructor.
- `Rgb(r, _, _) if r > 200` takes the first number out and adds a guard.

A guard does not count when the compiler checks the cases. That is why the last case, `Rgb(_, _, _)`, is there.

## Records

A record pattern names the fields it cares about. Other fields are ignored.

```hex
type user = {name: string, age: int, admin: bool}

let greet = (u: user): string =>
  switch u {
  | {admin: true, name} => `Welcome back, ${name}`
  | {age} if age < 18 => "Hello, young one"
  | {name, age: 18} => `${name} just turned 18`
  | {name} => `Hello, ${name}`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(greet({name: "Ada", age: 36, admin: true}))
  Console.log(greet({name: "Kid", age: 9, admin: false}))
  Console.log(greet({name: "Eve", age: 18, admin: false}))
  Console.log(greet({name: "Bob", age: 40, admin: false}))
  Ok()
}
```

```text
Welcome back, Ada
Hello, young one
Eve just turned 18
Hello, Bob
```

`{name}` takes the field `name` into a name `name`. `{admin: true}` matches only when the field has that value.

## Arrays and ranges

```hex
let first = (xs: array<int>): string =>
  switch xs {
  | [] => "empty"
  | [x] => `one: ${x}`
  | [x, y] => `two: ${x} ${y}`
  | [x, ...rest] => `${x} and ${Array.length(rest)} more`
  }

let grade = (score: int): string =>
  switch score {
  | 90..100 => "A"
  | 80..89 => "B"
  | _ => "C"
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(first([]))
  Console.log(first([7]))
  Console.log(first([7, 8]))
  Console.log(first([7, 8, 9, 10]))
  Console.log(grade(95))
  Console.log(grade(85))
  Console.log(grade(10))
  Ok()
}
```

```text
empty
one: 7
two: 7 8
7 and 3 more
A
B
C
```

`[x, ...rest]` takes the first item and the others. The cases above it cover the shorter arrays.

## Patterns inside patterns

Patterns nest, and `as` keeps the whole value.

```hex
let nested = (o: option<option<int>>): string =>
  switch o {
  | Some(Some(n)) => `value ${n}`
  | Some(None) => "inner none"
  | None => "outer none"
  }

let alias = (o: option<int>): string =>
  switch o {
  | Some(n) as whole => `${n} in ${whole}`
  | None => "none"
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(nested(Some(Some(3))))
  Console.log(nested(Some(None)))
  Console.log(alias(Some(4)))
  Ok()
}
```

```text
value 3
inner none
4 in Some(4)
```

## Take care with `_`

A name in a pattern makes a new name; it is not a comparison with a name that already exists. `_` matches anything.

A `_` that stands for a whole variant hides future cases. If you add a case to the variant later, the `switch` still builds, and the new case goes to `_` without a warning. When you want the compiler to point at each `switch` that needs a new case, name the cases instead of using `_`.

The exact rules are in the reference: [Control flow](/reference/6-control-flow).

Next: arrays.
