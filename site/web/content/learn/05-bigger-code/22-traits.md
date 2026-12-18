# Traits

A trait names something a type can do. `Eq`, `Ord`, `Hash` and `Show` are traits, and every type but a function has them without you writing anything.

```hex
type point = {x: int, y: int}

type level = Low | Mid | High

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log({x: 1, y: 2} == {x: 1, y: 2})
  Console.log(compare(Low, High))
  Console.log(Low < High)
  let names = Map.fromEntries([({x: 1, y: 2}, "a")])
  Console.log(names->Map.get({x: 1, y: 2}))
  Console.log({x: 1, y: 2})
  Ok()
}
```

```text
true
-1
true
Some("a")
{x: 1, y: 2}
```

- `Eq` lets `==` compare two values.
- `Ord` lets `<` and `compare` order them. A variant is ordered by the order of its cases.
- `Hash` lets a value be a key of a `Map` or an item of a `Set`.
- `Show` lets a value be printed, as `Console.log` does.

All four are made from the fields of the type, so a record of ints is ordered and hashed with no code.

## Your own trait

A trait is a name and the functions a type must have. `impl` says how one type does it.

```hex
type point = {x: int, y: int}

type level = Low | Mid | High

trait Describe = {
  let describe: self => string
}

impl Describe for point = {
  let describe = p => `(${p.x}, ${p.y})`
}

impl Describe for level = {
  let describe = l =>
    switch l {
    | Low => "low"
    | Mid => "middle"
    | High => "high"
    }
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Describe.describe({x: 1, y: 2}))
  Console.log(Describe.describe(High))
  Ok()
}
```

```text
(1, 2)
high
```

`self` is the type that has the trait. `Describe.describe` works on any type with an `impl`, and Hex picks the right one from the type of the value.

## Traits and generics

A generic function can ask for a trait with `where`. It then works on every type that has it.

```hex
type point = {x: int, y: int}

type level = Low | Mid | High

trait Describe = {
  let describe: self => string
}

impl Describe for point = {
  let describe = p => `(${p.x}, ${p.y})`
}

impl Describe for level = {
  let describe = l =>
    switch l {
    | Low => "low"
    | Mid => "middle"
    | High => "high"
    }
}

let show = (x: 'a): string where 'a: Describe => `<${Describe.describe(x)}>`

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(show(High))
  Console.log(show({x: 3, y: 4}))
  Ok()
}
```

```text
<high>
<(3, 4)>
```

`show` is written once and works for a `point` and a `level`. It does not work for a type with no `Describe`, and the error is found when you build.

The compiler decides which `impl` to use while building, so a call costs the same as one to a plain function.

The exact rules are in the reference: [Traits](/reference/8-traits).

Next: built-in traits.
