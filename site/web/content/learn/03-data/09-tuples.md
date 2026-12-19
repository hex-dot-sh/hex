# Tuples

A tuple holds a fixed number of values, and they may have different types. It is written with parentheses.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let pair = ("Ada", 36)
  Console.log(pair)
  Ok()
}
```

```text
("Ada", 36)
```

The type of `pair` is a string and an int, in that order. The size and the types of a tuple never change.

## Taking a tuple apart

A tuple has no names for its places, so you read it by its position, with a pattern on the left of `let`.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let (name, age) = ("Ada", 36)
  Console.log(`${name} is ${age}`)
  let (x, _, label) = (1.5, 2.5, "origin")
  Console.log(`${x} ${label}`)
  Ok()
}
```

```text
Ada is 36
1.5 origin
```

`_` is a place you do not need. The pattern must have the same number of places as the tuple.

## When to use one

A tuple is good for two or three values that belong together for a moment, such as a function that gives back a name and an age. For anything that lasts, use a record: its fields have names, and `user.age` is clearer than "the second place".

Two tuples are equal when their places are equal.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log((1, "a") == (1, "a"))
  Console.log((1, "a") == (2, "a"))
  Ok()
}
```

```text
true
false
```

The exact rules are in the reference: [Data types](/reference/7-data-types).

Next: records.
