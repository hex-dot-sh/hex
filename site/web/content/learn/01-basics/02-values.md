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

## Blocks

A block is code between `{` and `}`. Its value is its last line. A name made inside a block is not visible outside it.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let total = {
    let base = 100
    let tax = base * 2 / 10
    base + tax
  }
  Console.log(total)
  Ok()
}
```

```text
120
```

`base` and `tax` exist only inside the block. After it, only `total` is left.

An `if`, a function body and a `switch` case are blocks too, so they all work in this way.

## Using a name again

A later `let` with the same name makes a new value. The earlier one is hidden from then on. This is called shadowing. It may even have another type.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let port = 8080
  let port = port + 1
  Console.log(port)
  let port = "eighty"
  Console.log(port)
  Ok()
}
```

```text
8081
eighty
```

Nothing was changed. Each `let` made a new name that hides the old one.

## When a value must change: `let mut`

Some values change as the program runs: a total, a counter. Write `let mut` for those. The name can then be given a new value with `=`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut total = 0
  total = total + 5
  total = total * 2
  Console.log(total)
  Ok()
}
```

```text
10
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

`[1, 2, 3]` is an array, and `Array.push` is a function of the library that adds to the end of one. `a->Array.push(4)` is the call `Array.push(a, 4)`. It changes the array that `a` holds, and it is allowed only because `a` is a `let mut` name.

`b` still holds `[1, 2, 3]`. You never have to ask whether some other part of the program changed your value.

Records get a second rule, `mut` fields, in the lesson on changing data.

The exact rules are in the reference: [Bindings and blocks](/reference/4-bindings-and-blocks).

Next: types.
