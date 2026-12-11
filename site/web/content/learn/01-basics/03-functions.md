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

Next: strings.
