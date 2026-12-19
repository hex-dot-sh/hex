# Modules

A program grows past one file. In Hex, every file is a module. The name of the module is the name of the file, with its first letter made a capital: `geometry.hex` or `Geometry.hex` is the module `Geometry`.

```text
src/
  main.hex
  Geometry.hex
  net/
    Http.hex
```

`Http.hex` is the module `Http`. A folder only keeps files in order: it is not part of the name, so there is no `Net.Http`.

There is no `import`. A module is used by its name, wherever you are in the package.

## Two files

Here is `src/Geometry.hex`. Run builds it together with `src/main.hex`.

```hex run=distance file=src/Geometry.hex
/** A point on a plane. */
pub type point = {x: float, y: float}

let squared = (n: float): float => n * n

/** The distance between two points. */
pub let distance = (a: point, b: point): float =>
  Math.sqrt(squared(a.x - b.x) + squared(a.y - b.y))
```

And `src/main.hex`, which uses it by writing `Geometry.` before each name:

```hex run=distance file=src/main.hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let a: Geometry.point = {x: 0.0, y: 0.0}
  let b: Geometry.point = {x: 3.0, y: 4.0}
  Console.log(Geometry.distance(a, b))
  Ok()
}
```

`hex build` makes the program, and running it prints:

```text
5.0
```

Inside `Geometry.hex`, the names are written without `Geometry.`, as `squared` and `distance` are. A file does not name itself.

## What others can see

Things in a file are private to it unless they are marked. `squared` has no mark, so `main.hex` cannot use it. If it tries:

```hex run=private file=src/Geometry.hex
/** A point on a plane. */
pub type point = {x: float, y: float}

let squared = (n: float): float => n * n

/** The distance between two points. */
pub let distance = (a: point, b: point): float =>
  Math.sqrt(squared(a.x - b.x) + squared(a.y - b.y))
```

```hex run=private file=src/main.hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Geometry.squared(3.0))
  Ok()
}
```

then `hex build` stops, and says how to fix it:

```text
error: value `squared` is private to `./src/Geometry.hex`
 --> ./src/main.hex:2:24
  |
2 |   Console.log(Geometry.squared(3.0))
  |                        ^^^^^^^ private
 ::: ./src/Geometry.hex:4:5
  |
4 | let squared = (n: float): float => n * n
  |     ------- defined here without `pub`
  |
  = help: to use it from other files, mark it `pub let`

hex: could not build `./src/main.hex` (1 error)
```

The marks are:

| Mark | Visible to |
| --- | --- |
| none | this file only |
| `pub(package)` | any module of the same package |
| `pub` | any package that depends on this one |
| `pub opaque type` | the name of the type, but not its fields or constructors |

## Opaque types

An opaque type lets a module keep its rules. Outside the file, nobody can build a value by hand, so the only way is through the module's own functions.

This is `src/Geometry.hex`. A `money` can never be negative, because `money(-5)` is `None` and there is no other way in.

```hex run=money file=src/Geometry.hex
pub opaque type money = {cents: int}

pub let money = (cents: int): option<money> =>
  if cents < 0 { None } else { Some({cents: cents}) }

pub let cents = (m: money): int => m.cents
```

Another file that writes the fields does not build:

```hex run=money file=src/main.hex
pub let main = (_args: array<string>): result<unit, Error.t> => {
  let made: Geometry.money = {cents: 5}
  Console.log(made)
  Ok()
}
```

```text
error: the fields of `Geometry.money` are private to `./src/Geometry.hex`
 --> ./src/main.hex:2:30
  |
2 |   let made: Geometry.money = {cents: 5}
  |                              ^^^^^^^^^^ `Geometry.money` is an opaque type
  |
  = help: use the functions of `Geometry` instead

hex: could not build `./src/main.hex` (1 error)
```

## A module inside a file

A small group of things can be a module inside a file: `module Name = { ... }`. Everything in one file sees what is in it, so this is for naming, not for hiding.

`open` brings the `pub` names of a module in, so they need no prefix. In a block, it lasts for that block.

```hex
module Util = {
  pub let double = (n: int): int => n * 2
  pub let half = (n: int): int => n / 2
}

open Util

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(double(4))
  Console.log(Util.half(10))
  Ok()
}
```

```text
8
5
```

Use `open` rarely. A name with its module in front tells the reader where it comes from.

`include` copies the items of another module into this one. `Geometry` below has `square` as if it were written there.

```hex
module Shape = {
  pub let square = (n: int): int => n * n
}

module Geometry = {
  include Shape
  pub let cube = (n: int): int => n * square(n)
}

pub let main = (_args: array<string>): result<unit, Error.t> => {
  Console.log(Geometry.square(3))
  Console.log(Geometry.cube(3))
  Ok()
}
```

```text
9
27
```

Modules cannot use each other in a circle. If two files need the same thing, it goes in a third.

The exact rules are in the reference: [Modules and visibility](/reference/9-modules-and-visibility).

Next: packages.
