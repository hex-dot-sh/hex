# Choices and loops

`if` and `switch` choose between values. Both are expressions: they have a value, so you can bind it with `let` or return it. Loops, at the end of the lesson, repeat code.

The examples put each choice in a small function, such as `let sign = (n: int): string => ...`: it takes an `int` called `n` and gives a `string`. The next lesson is about functions.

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

`switch` compares a value with patterns, from the top. The first pattern that matches wins. The `for` in `main` runs its body once for each number of the array; loops come below.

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

Put the values in a tuple and match the tuple. Tuples have their own lesson soon.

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

`for n in 1 to 15` counts from 1 to 15, both included.

The tuple `(n % 3, n % 5)` is the two values together. The patterns are tuples too, with a number or `_` in each place.

A `switch` can do more than these patterns. The lesson on pattern matching, after the lessons on data, has the rest.

## Loops

`for` repeats its body for each number in a range, or for each item of an array. `to` counts up and `downto` counts down, and both ends are included.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  for i in 1 to 3 { Console.log(i) }
  for i in 3 downto 1 { Console.log(i) }
  for name in ["Ada", "Linus"] { Console.log(name) }
  Ok()
}
```

```text
1
2
3
3
2
1
Ada
Linus
```

`while` repeats as long as its condition is true. It is the loop to use when you do not know the count.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let mut n = 1
  while n < 100 {
    n = n * 3
  }
  Console.log(n)
  Ok()
}
```

```text
243
```

`n` is `let mut` because the loop changes it.

Inside a loop, `continue` goes to the next round and `break` leaves the loop. A loop itself has type `unit`: it has no value to give back.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  for i in 1 to 10 {
    if i % 2 == 0 { continue }
    if i > 7 { break }
    Console.log(i)
  }
  Ok()
}
```

```text
1
3
5
7
```

## Leaving a function early

`return` leaves the function at once with a value. The last line of a function is its result, so `return` is for the early exit.

```hex
let firstEven = (xs: array<int>): option<int> => {
  for x in xs {
    if x % 2 == 0 { return Some(x) }
  }
  None
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(firstEven([1, 3, 6, 8]))
  Console.log(firstEven([1, 3]))
  Ok()
}
```

```text
Some(6)
None
```

`firstEven` gives an `option`: `Some(6)` when there is an even number, and `None` when there is none. A later lesson is about `option`.

The exact rules are in the reference: [Control flow](/reference/6-control-flow) and [Early return](/reference/4-bindings-and-blocks#early-return).

Next: functions.
