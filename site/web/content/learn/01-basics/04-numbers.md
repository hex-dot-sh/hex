# Numbers and booleans

These are the types that Hex has built in. Strings have their own lesson.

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

## Arithmetic

`+`, `-`, `*`, `/` and `%` work on numbers of one type. `*`, `/` and `%` bind tighter than `+` and `-`, and parentheses change the order.

Integer division cuts toward zero, and `%` is the remainder.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(2 + 3 * 4)
  Console.log((2 + 3) * 4)
  Console.log(17 % 5)
  Console.log(-7 / 2)
  Console.log(-7 % 4)
  Ok()
}
```

```text
14
20
2
-3
-3
```

Dividing an `int` by zero is a panic.

## Past the limit

A whole number that goes past the limit of its type is a panic. Two other ways are there when you want them. `+%`, `-%` and `*%` wrap around. `Int.checkedAdd` gives an `option`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(250u8 +% 10u8)
  Console.log(0u8 -% 1u8)
  Console.log(Int.checkedAdd(1, 2))
  Console.log(Int.checkedAdd(9_223_372_036_854_775_807, 1))
  Ok()
}
```

```text
4
255
Some(3)
None
```

## Not a number

Dividing a `float` by zero is not a panic. `0.0 / 0.0` is NaN, "not a number". In most languages NaN is not equal to itself. In Hex it is, and it sorts after every other number. So floats work as keys of a `Map` and in a sort.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let nan = 0.0 / 0.0
  Console.log(nan == nan)
  Console.log(0.0 == -0.0)
  Console.log([3.0, nan, 1.0]->Array.toSorted(compare))
  Console.log(Float.isNaN(nan))
  Console.log(Float.ieeeEqual(nan, nan))
  Ok()
}
```

```text
true
true
[1.0, 3.0, NaN]
true
false
```

`Float.ieeeEqual` is the comparison of other languages, for when you need it.

## Booleans

A `bool` is `true` or `false`. `&&` is "and", `||` is "or", and `!` is "not". The comparisons `==`, `!=`, `<`, `<=`, `>` and `>=` give a `bool`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let age = 20
  Console.log(age >= 18 && age < 65)
  Console.log(age < 18 || age > 65)
  Console.log(!(age == 20))
  Ok()
}
```

```text
true
false
false
```

`&&` and `||` stop early: if the left side decides the answer, the right side is not run.

Comparisons do not chain. `1 < 2 < 3` is an error, and the message gives the fix: write `1 < 2 && 2 < 3`.

`==` compares by contents, for every type: two strings or two arrays are equal when they hold the same things. There is no equality of identity.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log("a" == "a")
  Console.log([1, 2] == [1, 2])
  Console.log('a')
  Console.log(())
  Ok()
}
```

```text
true
true
a
()
```

`unit` has one value, `()`. It is what an expression gives when it has nothing to say, such as `Console.log`.

The exact rules are in the reference: [Primitive types and literals](/reference/2-primitive-types-and-literals) and [Operators](/reference/3-operators).

Next: strings.
