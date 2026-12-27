# The pipe

The pipe `->` passes a value to a function as its first argument. The lesson on strings showed it. This lesson has the rest: chains, and a value that is not the first argument.

`x->f(a)` means `f(x, a)`. The value on the left goes in the first place of the call on the right.

```hex
let double = (n: int): int => n * 2
let addTo = (a: int, b: int): int => a + b

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(double(5))
  Console.log(5->double)
  Console.log(addTo(10, 5))
  Console.log(10->addTo(5))
  Ok()
}
```

```text
10
10
15
15
```

Both ways of each pair are the same program. When a function takes no more arguments, the parentheses are not needed: `5->double`.

## Chains

The pipe is for steps that follow each other. Read it from the top, as a list of what happens to the value.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let words = "  the quick  brown fox "
  let lengths = words
    ->String.trim
    ->String.toUpperCase
    ->String.split(" ")
    ->Array.filter(w => w != "")
    ->Array.map(w => String.length(w))
  Console.log(lengths)
  Ok()
}
```

```text
[3, 5, 5, 3]
```

Without the pipe the same program reads from the inside out:

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let words = "  the quick  brown fox "
  let lengths = Array.map(
    Array.filter(String.split(String.toUpperCase(String.trim(words)), " "), w => w != ""),
    w => String.length(w),
  )
  Console.log(lengths)
  Ok()
}
```

```text
[3, 5, 5, 3]
```

The last step of the pipe is the first to run. Most people find the first form easier.

## When the value is not the first argument

Write `_` where the value should go.

```hex
let addTo = (a: int, b: int): int => a + b

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log([1, 2, 3]->Array.map(addTo(_, 10)))
  Console.log(5->addTo(10, _))
  Ok()
}
```

```text
[11, 12, 13]
15
```

`addTo(_, 10)` is a new function that takes the missing argument. The `...` of the lesson on functions leaves out the last arguments, as in `add(10, ...)`. The `_` leaves out one argument in any place.

The exact rules are in the reference: [Operators](/reference/3-operators) and [Functions](/reference/5-functions).

Next: tuples.
