# Values

`let` gives a name to a value. The value does not change after that.

A string in backticks is a template. `${...}` puts a value into the text.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let count = 3
  let price = 2.5
  let name = "tea"
  let ready = true
  Console.log(`${count} x ${name} at ${price}, ready: ${ready}`)
  Ok()
}
```

```text
3 x tea at 2.5, ready: true
```

## The basic types

- `int` is a whole number, `3`.
- `float` has a decimal point, `2.5`.
- `string` is text, `"tea"`.
- `bool` is `true` or `false`.

Hex works out the type from the value. You can also write it: `let count: int = 3`.

There is no `null`. A value that may be missing has its own type, and a later lesson shows it.

## Numbers

Two ints divide as ints. Two floats divide as floats.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(7 / 2)
  Console.log(7.0 / 2.0)
  Ok()
}
```

```text
3
3.5
```

## A value does not change

This program, saved as `c.hex`, tries to give `count` a new value:

```hex ignore
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let count = 3
  count = 4
  Ok()
}
```

Hex refuses to build it:

```text
error: cannot assign to `count`, which is not mutable
 --> c.hex:3:3
  |
2 |   let count = 3
  |       ----- declared here without `mut`
3 |   count = 4
  |   ^^^^^ cannot assign
  |
  = help: declare it with `let mut count = ...`
```

A later lesson covers `let mut`.

Next: functions.
