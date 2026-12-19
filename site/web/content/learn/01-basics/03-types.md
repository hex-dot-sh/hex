# Types

Every value has a type. `3` is an `int`, `2.5` is a `float`, `"tea"` is a `string`. A type says what you can do with a value.

## You do not write the types

In the lessons so far there was almost no type in the code. Hex works out the type of every value from how it is made. This is called type inference. You write no type, and the compiler still knows all of them.

It reaches further than a literal: Hex follows a value through the whole program. If you add an `int` to a `string` anywhere, it stops the build.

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

The error is found when you build, not when a user runs the program.

## Writing a type

You may write a type when you want to. It goes after a colon. It must agree with the value, and it adds nothing the compiler did not know.

```hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let n: int = 3
  let names: array<string> = []
  Console.log(n)
  Console.log(names)
  Ok()
}
```

```text
3
[]
```

`[]` has no element to tell its type, so here the annotation is useful: it says `names` is an array of strings.

People write types most often on functions, as a later lesson shows.

## Your own types

`type` gives a name to a type. A new name for an existing type is an alias.

```hex
type id = int

type point = {x: float, y: float}

let origin: point = {x: 0.0, y: 0.0}

let next = (n: id): id => n + 1

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(next(41))
  Console.log(origin)
  Ok()
}
```

```text
42
{x: 0.0, y: 0.0}
```

`id` is another name for `int`, so `41` can be used where an `id` is expected. `point` is a record type. Records have their own lesson.

Type names start with a lower case letter, as values do.

The exact rules are in the reference: [Primitive types and literals](/reference/2-primitive-types-and-literals) and [Data types](/reference/7-data-types).

Next: numbers and booleans.
