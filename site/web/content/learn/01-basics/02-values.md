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

| Type | What it holds | Example |
| --- | --- | --- |
| `int` | a whole number, 64 bits, with a sign | `42`, `1_000_000`, `0xff` |
| `float` | a decimal number, 64-bit (IEEE 754) | `3.14`, `1e9` |
| `string` | text, UTF-8 | `"tea"` |
| `bool` | `true` or `false` | `true` |
| `char` | one Unicode character | `'a'` |
| `unit` | no value, written `()` | `()` |

`int` and `float` are the ones you use by default. A number with no suffix is an `int`, and a number with a decimal point is a `float`.

## Numbers of a fixed size

Sometimes the size matters: a file format, a network protocol, a column of a table. Hex has the sized types for that.

| Type | What it holds | Example |
| --- | --- | --- |
| `i8` `i16` `i32` `i64` `i128` | whole numbers with a sign | `7i32` |
| `u8` `u16` `u32` `u64` `u128` | whole numbers without a sign | `255u8` |
| `f32` | a decimal number, 32-bit | `1.5f32` |

The suffix after the number says which type it is. `int` is the same size as `i64`, and `float` is the 64-bit decimal number that other languages call `f64`. Hex has no type named `f64`: write `float`.

Numbers never convert on their own, not even from a small type to a large one. You ask for the change. Going to a larger type always works. Going to a smaller one may not fit, so it gives an `option`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let small = 7i32
  let byte = 255u8
  let big = 9_000_000_000i64
  let half = 1.5f32
  Console.log(`${small} ${byte} ${big} ${half}`)
  Console.log(Int.toFloat(42) / 5.0)
  Console.log(I32.fromInt(42))
  Console.log(I32.fromInt(9_000_000_000))
  Ok()
}
```

```text
7 255 9000000000 1.5
8.4
Some(42)
None
```

`I32.fromInt(42)` is `Some(42)`. `9_000_000_000` is too big for an `i32`, so the answer is `None`. A later lesson explains `option`.

An `int` that goes past its limit does not wrap around quietly. The program stops with a panic.

Mixing `int` and `float` is the same kind of mistake. Saved as `mix.hex`:

```hex ignore
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a = 1
  let b = 2.5
  Console.log(a + b)
  Ok()
}
```

```text
error: mismatched types
 --> mix.hex:4:19
  |
4 |   Console.log(a + b)
  |               - both sides must have the same type as this
  |                   ^ expected `int`, found `float`
  |
  = help: number types never convert implicitly; change one of them so both are `int` or both are `float`
```

## You do not write the types

Hex works out the type of every value from how it is made. `3` is an `int`, `2.5` is a `float`, `"tea"` is a `string`. You write no type here, and the compiler still knows all of them.

This is called type inference. It reaches further than a literal: Hex follows a value through the whole program. If you add an `int` to a `string` anywhere, it stops the build.

This program, saved as `types.hex`, does that:

```hex ignore
let count = 3

pub let main = (_args: array<string>): result<unit, Error.t> => {
  let total = count + "tea"
  Console.log(total)
  Ok()
}
```

```text
error: mismatched types
 --> types.hex:4:23
  |
4 |   let total = count + "tea"
  |               ----- both sides must have the same type as this
  |                       ^^^^^ expected `int`, found `string`
```

You may write a type when you want to: `let count: int = 3`. It must agree with the value, and it adds nothing the compiler did not know. People write types most often on functions, as the next lesson shows.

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

A name made with `let` keeps its value. This program, saved as `c.hex`, tries to give `count` a new value:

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

## When a value must change: `let mut`

Some values change as the program runs: a total, a counter. Write `let mut` for those. The name can then be given a new value with `=`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut total = 0
  for x in [1, 2, 3] {
    total = total + x
  }
  Console.log(total)
  Ok()
}
```

```text
6
```

`let mut` is a choice you make for one name. Everything else stays fixed, so a reader knows where to look for changes: only at the `let mut` names.

A `let mut` name keeps its type. `n` below starts as an `int`, so it cannot become a string. Saved as `change.hex`:

```hex ignore
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut n = 1
  n = "one"
  Console.log(n)
  Ok()
}
```

```text
error: mismatched types
 --> change.hex:3:7
  |
3 |   n = "one"
  |   - this is what is assigned to
  |       ^^^^^ expected `int`, found `string`
```

### A change never reaches another name

Data can be held by two names. A change made through one name is never seen through the other. Hex copies the data when the first change is made, and changes it in place after that.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut a = [1, 2, 3]
  let b = a
  a->Array.push(4)
  Console.log(a)
  Console.log(b)
  Ok()
}
```

```text
[1, 2, 3, 4]
[1, 2, 3]
```

`b` still holds `[1, 2, 3]`. You never have to ask whether some other part of the program changed your value.

A `let mut` name stays inside its function: it cannot be returned as a variable, only its current value can. Records get a second rule, `mut` fields, in a later lesson.

Next: functions.
