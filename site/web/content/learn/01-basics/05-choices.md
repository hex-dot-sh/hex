# Choices

`if` and `switch` choose between values. Both are expressions: they have a value, so you can bind it with `let` or return it.

## if

Every branch must give the same type.

```hex
let sign = (n: int): string =>
  if n < 0 { "negative" } else if n == 0 { "zero" } else { "positive" }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(sign(-4))
  Console.log(sign(0))
  Console.log(sign(9))
  let label = if 3 > 2 { "yes" } else { "no" }
  Console.log(label)
  Ok()
}
```

```text
negative
zero
positive
yes
```

An `if` with no `else` has type `unit`. It is for actions, not for values.

## switch

`switch` compares a value with patterns, from the top. The first pattern that matches wins.

```hex
let describe = (n: int): string =>
  switch n {
  | 0 => "none"
  | 1 => "one"
  | n if n < 0 => "below zero"
  | 2..9 => "a few"
  | _ => "many"
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  for n in [0, 1, 5, 40, -3] {
    Console.log(describe(n))
  }
  Ok()
}
```

```text
none
one
a few
many
below zero
```

These patterns are used above:

- `0` and `1` match that value.
- `2..9` matches a range, both ends included.
- `n if n < 0` binds the value to `n` and adds a guard: the pattern matches only if the guard is true.
- `_` matches anything. It goes last.

## Matching two values at once

Put the values in a tuple and match the tuple.

```hex
let fizz = (n: int): string =>
  switch (n % 3, n % 5) {
  | (0, 0) => "FizzBuzz"
  | (0, _) => "Fizz"
  | (_, 0) => "Buzz"
  | _ => `${n}`
  }

pub let main = (_args: array<string>): result<unit, Error.t> => {
  for n in 1 to 15 {
    Console.log(fizz(n))
  }
  Ok()
}
```

```text
1
2
Fizz
4
Buzz
Fizz
7
8
Fizz
Buzz
11
Fizz
13
14
FizzBuzz
```

`for n in 1 to 15` counts from 1 to 15, both included. Loops have their own lesson.

Next: records.
