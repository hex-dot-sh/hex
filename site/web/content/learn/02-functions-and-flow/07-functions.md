# Functions

A function is a value. It is written `(parameters) => body`.

```hex
let add = (a: int, b: int): int => a + b

let area = (w: float, h: float): float => w * h

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(add(2, 3))
  Console.log(area(2.0, 4.5))
  Ok()
}
```

```text
5
9.0
```

The type after the parameters, `: int`, is what the function returns. The body is one expression, and its value is the result.

## You may leave the types out

The types above are optional. Hex works them out from the body.

```hex
let add = (a, b) => a + b

let double = x => x * 2

let describe = (name, ~times=1) => `${name} x${times}`

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(add(2, 3))
  Console.log(add(1.5, 2.0))
  Console.log(double(21))
  Console.log(describe("tea"))
  Console.log(describe("tea", ~times=3))
  Ok()
}
```

```text
5
3.5
42
tea x1
tea x3
```

`add` has no types, and it works on `int` and on `float`. The `+` in its body asks only that both values are numbers of one type. Hex keeps `add` general, and each call gets the type it needs. A later lesson on generics explains how.

`describe` shows the other direction. Its second parameter starts with `~` and has a default, `1`; the next part explains both. The default tells Hex that `~times` is an `int`.

Write the types when they help a reader: on a function other files use, or when you want the compiler to check your intent. Leave them out for short helpers.

## Labeled arguments

A parameter that starts with `~` has a label. The caller writes the label, so the call says what each value is.

A parameter can have a default. The caller may leave it out.

```hex
let greet = (~name: string, ~greeting: string="Hello"): string => `${greeting}, ${name}`

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(greet(~name="Ada"))
  Console.log(greet(~greeting="Hi", ~name="Grace"))
  Ok()
}
```

```text
Hello, Ada
Hi, Grace
```

Labeled arguments can come in any order.

A parameter written with `=?` may be left out too, and has no default. The function gets an `option`: `Some` of what the caller gave, or `None`.

```hex
let dial = (~host: string, ~port: option<int>=?): string =>
  switch port {
  | Some(p) => `${host}:${p}`
  | None => `${host}:443`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(dial(~host="hex.sh"))
  Console.log(dial(~host="hex.sh", ~port=8080))
  Ok()
}
```

```text
hex.sh:443
hex.sh:8080
```

The caller writes `~port=8080`, not `Some(8080)`. The `switch` has one case for each of the two shapes, and `Some(p)` gives the name `p` to the value inside. A later lesson explains `option`.

## Too few arguments

A call with too few arguments is an error. Saved as `d.hex`, this program does not build:

```hex ignore
let add = (a: int, b: int): int => a + b

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(add(1))
  Ok()
}
```

The message names the fix:

```text
error: this function takes 2 arguments, but 1 was given
 --> d.hex:4:15
  |
4 |   Console.log(add(1))
  |               ^^^^^^ 1 argument
  |               --- takes 2 arguments
  |
  = help: pass the missing arguments, or write `...` last for partial application
```

## Functions are values

A function is a value like any other. It can be passed to another function, and a function can give one back. A short function with no name, written in place, is common as an argument.

```hex
let twice = (f: int => int, x: int): int => f(f(x))

let makeAdder = (n: int): (int => int) => x => x + n

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log([1, 2, 3]->Array.map(x => x * 2))
  Console.log(twice(x => x + 3, 10))
  let factor = 3
  let times = n => n * factor
  Console.log(times(5))
  let add5 = makeAdder(5)
  Console.log(add5(1))
  Ok()
}
```

```text
[2, 4, 6]
16
15
6
```

- `x => x * 2` is a function with one parameter. With two or more, or none, write the parentheses: `(a, b) => a + b`, `() => "hi"`.
- `int => int` is the type of a function from an `int` to an `int`.
- `times` uses `factor`, which is outside it. A function keeps the values it uses, so `makeAdder(5)` gives a function that still has its `5`.

## A function that calls itself

A function can use its own name only if it is made with `let rec`. Two functions that call each other are joined with `and`.

```hex
let rec factorial = (n: int): int => if n <= 1 { 1 } else { n * factorial(n - 1) }

let rec isEven = (n: int): bool => n == 0 || isOdd(n - 1)
and isOdd = (n: int): bool => n != 0 && isEven(n - 1)

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(factorial(5))
  Console.log(isEven(10))
  Ok()
}
```

```text
120
true
```

A call that is the last thing a function does takes no room on the stack. So a function that calls itself this way can go round as often as a loop.

```hex
let rec sumTo = (n: int, total: int): int =>
  if n == 0 { total } else { sumTo(n - 1, total + n) }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(sumTo(5_000_000, 0))
  Ok()
}
```

```text
12500002500000
```

## Giving only some arguments

To fix the first arguments of a function and get a new function, write `...` last. It must be written: leaving arguments out by mistake stays an error.

```hex
let add = (a: int, b: int): int => a + b

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let add10 = add(10, ...)
  Console.log(add10(5))
  Ok()
}
```

```text
15
```

The exact rules are in the reference: [Functions](/reference/5-functions).

Next: the pipe.
