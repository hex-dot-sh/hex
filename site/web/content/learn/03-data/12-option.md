# Option

Some values may be missing: the first item of an empty array, a number read from text that is not a number. Many languages use `null` for this, and a forgotten check crashes the program.

Hex has no `null`. A value that may be missing has the type `option`. It is a variant with two cases: `Some(value)` and `None`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let names = ["Ada", "Linus"]
  Console.log(names[0])
  Console.log(names[5])
  Console.log(Int.parse("42"))
  Console.log(Int.parse("forty-two"))
  Ok()
}
```

```text
Some("Ada")
None
Some(42)
None
```

`names[5]` and `Int.parse` do not guess. When there is nothing to give, the answer is `None`. This is why the library has no `-1` for "not found", and no `undefined`.

## You must handle None

You cannot use an `option<int>` as an `int`. The type system makes you say what happens when the value is missing. The plain way is `switch`:

```hex
let describe = (found: option<int>): string =>
  switch found {
  | Some(n) => `found ${n}`
  | None => "not found"
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(describe(Int.parse("7")))
  Console.log(describe(Int.parse("x")))
  Ok()
}
```

```text
found 7
not found
```

If you leave out the `None` case, the program does not build, as for any variant.

## A default, and other shortcuts

When all you need is a default, write `??`. `a ?? b` is the value inside `a`, or `b` when there is none.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let names = ["Ada", "Linus"]
  Console.log(names[0] ?? "nobody")
  Console.log(names[5] ?? "nobody")
  Console.log(names[5] ?? names[1] ?? "nobody")
  Console.log((Int.parse("42") ?? 0) + 1)
  Ok()
}
```

```text
Ada
nobody
Linus
43
```

The right side runs only when it is needed. Next to `&&`, `||` or a comparison, put `??` in parentheses, as in `(age ?? 0) > 17`.

The `Option` module has the other usual cases.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Int.parse("21")->Option.map(n => n * 2))
  Console.log(Int.parse("x")->Option.map(n => n * 2))
  Console.log(Int.parse("5")->Option.filter(n => n > 10))
  Console.log(Int.parse("5")->Option.isSome)
  Ok()
}
```

```text
Some(42)
None
None
true
```

- `Option.getOr(default)` is `??` as a function, for the end of a `->` chain.
- `Option.map(f)` changes the value inside with `f`, and leaves `None` as it is.
- `Option.filter(f)` keeps the value only if `f` says true.
- `Option.isSome` and `Option.isNone` ask a yes or no question.

`Option.flatMap` is `map` for a function that itself gives an `option`. Without it you would get an option inside an option.

## Leaving early with let ... else

When there is nothing to do without the value, stop the function. `let Some(x) = ... else { ... }` takes the value out, and the `else` block runs when there is none. It must leave the function.

```hex
let sum = (a: string, b: string): option<int> => {
  let Some(x) = Int.parse(a) else { return None }
  let Some(y) = Int.parse(b) else { return None }
  Some(x + y)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(sum("1", "2"))
  Console.log(sum("1", "x"))
  Ok()
}
```

```text
Some(3)
None
```

After the `let`, `x` and `y` are plain ints. The code below reads as if nothing could be missing.

## From option to result

An `option` says that something is missing, not why. `Option.okOr` turns `None` into an error with the reason you give, which gives a `result`. The next lesson is about results.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Int.parse("9")->Option.okOr("not a number"))
  Console.log(Int.parse("z")->Option.okOr("not a number"))
  Ok()
}
```

```text
Ok(9)
Error("not a number")
```

An optional field of a record, `age?: int`, is read as an `option` too.

To look it up later: [Types](/learn/syntax#types) and [Errors](/learn/syntax#errors). Every function is in the library: [Option](/std/Option).

Next: results and errors.
